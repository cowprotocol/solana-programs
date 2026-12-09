//! Integration tests for creating a settlement-owned order: an order owned by
//! the settlement state PDA, gated by the settlement-owned-order authority, to
//! sell the fees that accumulate in the buffer accounts. The order goes
//! through the unified `CreateOrder` instruction: the authority signs in the
//! owner's place, and the state PDA trails the accounts so the program can
//! check it. Settling such an order is covered in
//! `settle_settlement_owned_order.rs`.

use cow_settlement::pda::state::STATE_PDA;
use cow_settlement_client::cow_settlement_interface::{
    data::intent::{EncodedOrderIntent, OrderIntent},
    instruction::create_order::CreateOrder,
    pda::order::find_order_pda,
    Instruction, SettlementError,
};
use cow_settlement_client::instruction::CreateSettlementOwnedOrder;
use cow_settlement_client::pda::order::DecodedOrderAccount;
use litesvm::{types::TransactionMetadata, LiteSVM};
use solana_sdk::{
    account::Account,
    instruction::InstructionError,
    program_error::ProgramError,
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    transaction::{Transaction, TransactionError},
};

use crate::common::{
    assert_instruction_error,
    benchmark::{send_transaction_metered, BenchLabel},
    create_account,
    order::sample_intent,
    send_with_signers, setup_init, signed_tx, strip_signer, unique_keypair, InitializedParams,
};

mod common;

#[test]
fn places_an_order_owned_by_the_state_pda() {
    let (mut svm, params) = setup_init();

    let intent = sample_intent(params.state_pda, 0);
    let ix = CreateSettlementOwnedOrder {
        program_id: params.program_id,
        authority: params.settlement_owned_order.pubkey(),
        created_by: params.payer.pubkey(),
        intent: &intent,
    };
    let tx = signed_tx(&svm, &params.payer, &params.settlement_owned_order, ix);
    send_transaction_metered(&mut svm, tx, BenchLabel::CreateOrder)
        .expect("creating a settlement-owned order should succeed");

    let (order_pda, bump) = find_order_pda(&params.program_id, &intent.uid());
    let account = svm
        .get_account(&order_pda)
        .expect("the order PDA should exist after placement");
    assert_eq!(
        account.owner, params.program_id,
        "the order PDA must be owned by the settlement program"
    );
    let DecodedOrderAccount {
        cancelled,
        amount_withdrawn,
        amount_received,
        created_by,
        intent: decoded_intent,
        bump: decoded_bump,
    } = DecodedOrderAccount::try_from(&account.data[..]).expect("the order PDA must decode");
    assert_eq!(decoded_intent, intent, "the stored intent must match");
    assert_eq!(
        decoded_intent.owner, params.state_pda,
        "the program must force the order's owner to the state PDA"
    );
    assert_eq!(
        created_by,
        params.payer.pubkey(),
        "the payer must be recorded as created_by, so the rent refunds to it"
    );
    assert!(!cancelled, "a fresh order isn't cancelled");
    assert_eq!(amount_withdrawn, 0);
    assert_eq!(amount_received, 0);
    assert_eq!(decoded_bump, bump);
}

#[test]
fn client_builder_matches_the_interface_builder() {
    // The convenience wrapper must emit exactly the unified instruction the
    // failure-mode tests build by hand: the authority in the owner slot and
    // the state PDA trailing the accounts.
    let f = Fixture::new();
    let client = CreateSettlementOwnedOrder {
        program_id: f.params.program_id,
        authority: f.authority.pubkey(),
        created_by: f.params.payer.pubkey(),
        intent: &f.intent,
    }
    .into();
    assert_eq!(f.instruction(), client);
}

#[test]
fn rejects_a_caller_that_is_not_the_settlement_owned_order_authority() {
    let (mut svm, params) = setup_init();
    let intent = sample_intent(params.state_pda, 0);

    // An unrelated signer isn't the settlement-owned-order authority recorded in state.
    let impostor = unique_keypair();
    let ix = CreateSettlementOwnedOrder {
        program_id: params.program_id,
        authority: impostor.pubkey(),
        created_by: params.payer.pubkey(),
        intent: &intent,
    };
    let result = send_with_signers(&mut svm, &params.payer, &[&impostor], &[ix.into()]);
    assert_instruction_error(result, SettlementError::UnauthorizedSettlementOwnedOrder);
}

#[test]
fn rejects_an_order_not_owned_by_the_state_pda() {
    let (mut svm, params) = setup_init();
    // Owned by an arbitrary account rather than the state PDA.
    let intent = sample_intent(unique_keypair().pubkey(), 0);

    let ix = CreateSettlementOwnedOrder {
        program_id: params.program_id,
        authority: params.settlement_owned_order.pubkey(),
        created_by: params.payer.pubkey(),
        intent: &intent,
    };
    let result = send_with_signers(
        &mut svm,
        &params.payer,
        &[&params.settlement_owned_order],
        &[ix.into()],
    );
    assert_instruction_error(result, SettlementError::OwnerMismatch);
}

/// A well-formed settlement-owned creation, built through the interface
/// builder so the failure-mode tests can mutate it: the authority signs in
/// the owner's place, with the canonical state PDA trailing the accounts.
struct Fixture {
    svm: LiteSVM,
    params: InitializedParams,
    intent: OrderIntent,
    authority: Keypair,
    create: CreateOrder,
    /// Accounts whose signer flag is stripped from the instruction.
    unsigned: Vec<Pubkey>,
}

impl Fixture {
    fn new() -> Self {
        let (svm, params) = setup_init();
        let authority = params.settlement_owned_order.insecure_clone();
        let intent = sample_intent(STATE_PDA, 0);
        let encoded = EncodedOrderIntent::from(&intent);
        let (order_pda, _bump) = find_order_pda(&params.program_id, &encoded.hash());
        let create = CreateOrder {
            program_id: params.program_id,
            owner: authority.pubkey(),
            created_by: params.payer.pubkey(),
            order_pda,
            intent_bytes: (&encoded).into(),
            state_pda: Some(STATE_PDA),
        };
        Self {
            svm,
            params,
            intent,
            authority,
            create,
            unsigned: Vec::new(),
        }
    }

    fn order_pda(&self) -> Pubkey {
        find_order_pda(&self.params.program_id, &self.intent.uid()).0
    }

    fn instruction(&self) -> Instruction {
        let mut ix = Instruction::from(self.create.clone());
        for key in &self.unsigned {
            strip_signer(&mut ix, key);
        }
        ix
    }

    fn transaction(&self) -> Transaction {
        let ix = self.instruction();
        // Only sign as the authority if the instruction still asks for its
        // signature: an extra signature would fail at the transaction level
        // instead of inside the handler.
        let authority_signs = ix
            .accounts
            .iter()
            .any(|meta| meta.is_signer && meta.pubkey == self.authority.pubkey());
        let mut signers = vec![&self.params.payer];
        if authority_signs {
            signers.push(&self.authority);
        }
        Transaction::new_signed_with_payer(
            &[ix],
            Some(&self.params.payer.pubkey()),
            &signers,
            self.svm.latest_blockhash(),
        )
    }

    fn send(&mut self) -> Result<TransactionMetadata, TransactionError> {
        let tx = self.transaction();
        self.svm.send_transaction(tx).map_err(|failed| failed.err)
    }

    /// Send the creation, expecting it to fail with `expected` and to leave no
    /// order PDA behind.
    #[track_caller]
    fn assert_rejected(&mut self, expected: impl Into<InstructionError>) {
        let order_pda = self.order_pda();
        let before = self.svm.get_account(&order_pda);
        let result = self.send();
        assert_instruction_error(result, expected);
        assert_eq!(
            self.svm.get_account(&order_pda),
            before,
            "a rejected creation must leave no order PDA behind",
        );
    }

    /// Drop the trailing state PDA account.
    fn omit_state_pda(&mut self) {
        assert_eq!(
            self.create.state_pda.take(),
            Some(STATE_PDA),
            "the creation must pass the state PDA",
        );
    }

    /// Point the state PDA slot at a well-formed copy that isn't the canonical
    /// state PDA.
    fn use_non_canonical_state_pda(&mut self) {
        let state = self
            .svm
            .get_account(&STATE_PDA)
            .expect("state account must exist after initialization");
        let copy = create_account(&mut self.svm, &state.owner, &state.data);
        assert_eq!(
            self.create.state_pda.replace(copy),
            Some(STATE_PDA),
            "the creation must pass the state PDA",
        );
    }

    /// Wipe the state account, as before `Initialize`: there's no authority
    /// left to check against.
    fn uninitialize_state(&mut self) {
        self.svm
            .set_account(STATE_PDA, Account::default())
            .expect("set_account should succeed");
    }

    /// Keep the authority in the owner slot, but without its signature.
    fn unsign_authority(&mut self) {
        self.unsigned.push(self.authority.pubkey());
    }
}

mod failures {
    use super::*;

    #[test]
    fn rejects_missing_state_pda() {
        let mut f = Fixture::new();
        f.omit_state_pda();
        // The runtime maps the handler's error to a deprecated
        // `InstructionError` variant, so go through its code rather than
        // naming the variant.
        f.assert_rejected(InstructionError::from(u64::from(
            ProgramError::NotEnoughAccountKeys,
        )));
    }

    #[test]
    fn rejects_non_canonical_state_pda() {
        let mut f = Fixture::new();
        f.use_non_canonical_state_pda();
        f.assert_rejected(SettlementError::StateAccountMismatch);
    }

    #[test]
    fn rejects_unsigned_authority() {
        let mut f = Fixture::new();
        f.unsign_authority();
        // The owner slot's signature is checked before anything else.
        f.assert_rejected(InstructionError::MissingRequiredSignature);
    }

    #[test]
    fn rejects_uninitialized_state() {
        let mut f = Fixture::new();
        f.uninitialize_state();
        f.assert_rejected(InstructionError::InvalidAccountData);
    }
}
