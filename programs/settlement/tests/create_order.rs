use cow_settlement_client::cow_settlement_interface::{
    data::{
        intent::{fixtures, hash_bytes, EncodedOrderIntent, OrderIntent},
        order::SIZE,
    },
    instruction::create_order::CreateOrder,
    pda::order::{find_order_pda, order_pda_seeds},
    SettlementError,
};
use cow_settlement_client::pda::order::DecodedOrderAccount;
use cow_settlement_interface::data::intent::{Flags, OrderKind};
use solana_sdk::{
    instruction::InstructionError,
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    transaction::{Transaction, TransactionError},
};

use crate::common::{
    benchmark::{send_transaction_metered, BenchLabel},
    signed_tx, unique_pubkey,
};

mod common;

fn sample_intent(owner: Pubkey) -> OrderIntent {
    OrderIntent {
        owner,
        ..fixtures::sample_intent(Flags {
            kind: OrderKind::Sell,
            partially_fillable: false,
        })
    }
}

fn encode_and_derive(
    intent: &OrderIntent,
    program_id: &Pubkey,
) -> ([u8; EncodedOrderIntent::SIZE], Pubkey, u8) {
    let encoded = EncodedOrderIntent::from(intent);
    let bytes: [u8; EncodedOrderIntent::SIZE] = (&encoded).into();
    let (pda, bump) = find_order_pda(program_id, &encoded.hash());
    (bytes, pda, bump)
}

#[test]
fn happy_path_creates_order_pda_with_expected_body() {
    let (mut svm, program_id, owner) = common::setup();

    let intent = sample_intent(owner.pubkey());
    let (encoded, pda, bump) = encode_and_derive(&intent, &program_id);

    // `owner` doubles as `created_by` here: the same address may fill both
    // slots, which is the common case. It also pays the tx fee.
    let ix = CreateOrder {
        program_id,
        owner: owner.pubkey(),
        created_by: owner.pubkey(),
        order_pda: pda,
        intent_bytes: encoded,
        state_pda: None,
    };
    let tx = signed_tx(&svm, &owner, &owner, ix);
    send_transaction_metered(&mut svm, tx, BenchLabel::CreateOrder)
        .expect("create_order should succeed");

    let account = svm
        .get_account(&pda)
        .expect("order PDA should exist after create_order");
    assert_eq!(
        account.owner, program_id,
        "PDA must be owned by the program"
    );
    assert_eq!(
        account.data.len(),
        SIZE,
        "PDA must be sized to the order body",
    );

    let expected_body = DecodedOrderAccount {
        bump,
        cancelled: false,
        amount_withdrawn: 0,
        amount_received: 0,
        created_by: owner.pubkey(),
        intent: intent.clone(),
    }
    .encode();
    assert_eq!(
        account.data, expected_body,
        "PDA body must match expected layout"
    );

    // Rent-exempt sanity: the PDA must hold exactly the rent minimum for
    // its size.
    let rent = svm.minimum_balance_for_rent_exemption(SIZE);
    assert!(
        account.lamports == rent,
        "PDA must be rent-exempt: {} < {}",
        account.lamports,
        rent,
    );
}

#[test]
fn creates_order_with_separate_fee_payers() {
    // Three distinct roles: `fee_payer` pays the tx fee, `owner` only
    // authenticates the order, and `created_by` funds the PDA's rent. This is
    // the rent-delegation case (e.g. when `owner` is a PDA).
    let (mut svm, program_id, fee_payer) = common::setup();
    let owner = Keypair::new_from_array([42; 32]);
    let created_by = Keypair::new_from_array([43; 32]);
    svm.airdrop(&created_by.pubkey(), 1_000_000_000)
        .expect("airdrop to created_by should succeed");

    let intent = sample_intent(owner.pubkey());
    let (encoded, pda, bump) = encode_and_derive(&intent, &program_id);

    let fee_payer_before = common::lamports(&svm, &fee_payer.pubkey());
    let owner_before = common::lamports(&svm, &owner.pubkey());
    let created_by_before = common::lamports(&svm, &created_by.pubkey());

    let ix = CreateOrder {
        program_id,
        owner: owner.pubkey(),
        created_by: created_by.pubkey(),
        order_pda: pda,
        intent_bytes: encoded,
        state_pda: None,
    }
    .into();
    let tx = Transaction::new_signed_with_payer(
        &[ix],
        Some(&fee_payer.pubkey()),
        &[&fee_payer, &owner, &created_by],
        svm.latest_blockhash(),
    );
    let receipt = svm
        .send_transaction(tx)
        .expect("create_order should succeed");

    let fee_payer_after = common::lamports(&svm, &fee_payer.pubkey());
    let owner_after = common::lamports(&svm, &owner.pubkey());
    let created_by_after = common::lamports(&svm, &created_by.pubkey());

    let rent = svm.minimum_balance_for_rent_exemption(SIZE);

    // `created_by` funded the new PDA's rent in full.
    assert_eq!(created_by_before - created_by_after, rent);
    // `owner` only authenticated the order; it paid nothing.
    assert_eq!(owner_before, owner_after);
    // `fee_payer` was charged only the transaction fee, not the rent.
    assert_eq!(fee_payer_before - fee_payer_after, receipt.fee);
    // Sanity check: fee doesn't include rent.
    assert!(rent > receipt.fee);

    // The body records `created_by`, not `owner`.
    let account = svm
        .get_account(&pda)
        .expect("order PDA should exist after create_order");
    let expected_body = DecodedOrderAccount {
        bump,
        cancelled: false,
        amount_withdrawn: 0,
        amount_received: 0,
        created_by: created_by.pubkey(),
        intent,
    }
    .encode();
    assert_eq!(
        account.data, expected_body,
        "PDA body must record created_by, not owner"
    );
}

#[test]
fn rejects_arbitrary_wrong_pda() {
    let (mut svm, program_id, owner) = common::setup();

    let intent = sample_intent(owner.pubkey());
    let (encoded, _canonical_pda, _bump) = encode_and_derive(&intent, &program_id);

    // Hand the client helper a deliberately wrong address; it forwards the
    // PDA we give it rather than deriving the canonical one.
    let wrong_pda = unique_pubkey();
    let ix = CreateOrder {
        program_id,
        owner: owner.pubkey(),
        created_by: owner.pubkey(),
        order_pda: wrong_pda,
        intent_bytes: encoded,
        state_pda: None,
    };
    let tx = signed_tx(&svm, &owner, &owner, ix);

    common::pda::assert_rejected_as_noncanonical(&mut svm, tx, &wrong_pda);
}

#[test]
fn rejects_non_canonical_bump_pda() {
    let (mut svm, program_id, fee_payer) = common::setup();

    let intent = sample_intent(fee_payer.pubkey());
    let encoded = EncodedOrderIntent::from(&intent);
    let bytes: [u8; EncodedOrderIntent::SIZE] = (&encoded).into();
    let uid = encoded.hash();

    let (_bump, non_canonical_pda) =
        common::pda::find_noncanonical_pda(&program_id, order_pda_seeds(&uid));

    let ix = CreateOrder {
        program_id,
        owner: fee_payer.pubkey(),
        created_by: fee_payer.pubkey(),
        order_pda: non_canonical_pda,
        intent_bytes: bytes,
        state_pda: None,
    };
    let tx = signed_tx(&svm, &fee_payer, &fee_payer, ix);
    common::pda::assert_rejected_as_noncanonical(&mut svm, tx, &non_canonical_pda);
}

#[test]
fn creates_order_when_address_is_prefunded() {
    let (mut svm, program_id, fee_payer) = common::setup();
    let intent = sample_intent(fee_payer.pubkey());
    let (encoded, pda, _) = encode_and_derive(&intent, &program_id);

    common::pda::assert_security_creation_survives_prefund(&mut svm, &pda, |svm| {
        let ix = CreateOrder {
            program_id,
            owner: fee_payer.pubkey(),
            created_by: fee_payer.pubkey(),
            order_pda: pda,
            intent_bytes: encoded,
            state_pda: None,
        };
        signed_tx(svm, &fee_payer, &fee_payer, ix)
    });
}

#[test]
fn rejects_recreating_existing_order() {
    let (mut svm, program_id, fee_payer) = common::setup();
    let intent = sample_intent(fee_payer.pubkey());
    let (encoded, pda, _) = encode_and_derive(&intent, &program_id);

    common::pda::assert_recreate_is_rejected(&mut svm, &pda, |svm| {
        let ix = CreateOrder {
            program_id,
            owner: fee_payer.pubkey(),
            created_by: fee_payer.pubkey(),
            order_pda: pda,
            intent_bytes: encoded,
            state_pda: None,
        };
        signed_tx(svm, &fee_payer, &fee_payer, ix)
    });
}

#[test]
fn rejects_recreating_order_with_a_different_creator() {
    let (mut svm, program_id, fee_payer) = common::setup();
    let another_fee_payer = Keypair::new_from_array([43; 32]);
    svm.airdrop(&another_fee_payer.pubkey(), 1_000_000_000)
        .expect("airdrop to another_fee_payer should succeed");

    let intent = sample_intent(fee_payer.pubkey());
    let (encoded, pda, _bump) = encode_and_derive(&intent, &program_id);

    // First creation populates the PDA, recording `fee_payer` as `created_by`.
    let ix = CreateOrder {
        program_id,
        owner: fee_payer.pubkey(),
        created_by: fee_payer.pubkey(),
        order_pda: pda,
        intent_bytes: encoded,
        state_pda: None,
    };
    let tx = signed_tx(&svm, &fee_payer, &fee_payer, ix);
    svm.send_transaction(tx)
        .expect("first create_order should succeed");
    let before = svm.get_account(&pda).expect("order PDA should exist");

    // The second call uses a different `created_by`, but the order already
    // exists, so it must be rejected and leave the stored order (including its
    // `created_by`) byte-for-byte unchanged.
    let ix = CreateOrder {
        program_id,
        owner: fee_payer.pubkey(),
        created_by: another_fee_payer.pubkey(),
        order_pda: pda,
        intent_bytes: encoded,
        state_pda: None,
    };
    let tx = signed_tx(&svm, &another_fee_payer, &fee_payer, ix);
    let err = svm
        .send_transaction(tx)
        .expect_err("recreating an existing order must be rejected");
    assert_eq!(
        err.err,
        TransactionError::InstructionError(0, InstructionError::AccountAlreadyInitialized),
    );

    let after = svm.get_account(&pda).expect("order PDA should still exist");
    assert_eq!(before, after, "rejected create must not modify the order");
}

#[test]
fn rejects_when_intent_owner_differs_from_signer() {
    let (mut svm, program_id, fee_payer) = common::setup();

    // `intent.owner` is a fresh pubkey, distinct from `fee_payer.pubkey()`
    // who is the only signer for the `owner` slot.
    let intent_owner = unique_pubkey();
    let intent = sample_intent(intent_owner);
    let (encoded, pda, _bump) = encode_and_derive(&intent, &program_id);

    let ix = CreateOrder {
        program_id,
        owner: fee_payer.pubkey(),
        created_by: fee_payer.pubkey(),
        order_pda: pda,
        intent_bytes: encoded,
        state_pda: None,
    };
    let tx = signed_tx(&svm, &fee_payer, &fee_payer, ix);
    let err = svm
        .send_transaction(tx)
        .expect_err("create_order must reject when intent.owner differs from the signer");
    let expected_failing_instruction_index = 0;
    assert_eq!(
        err.err,
        TransactionError::InstructionError(
            expected_failing_instruction_index,
            SettlementError::OwnerMismatch.into(),
        ),
        "expected MismatchingSettlePair at instruction {expected_failing_instruction_index}"
    );
}

#[test]
fn rejects_zero_amount() {
    let (mut svm, program_id, owner) = common::setup();

    for offset in [fixtures::SELL_AMOUNT_OFFSET, fixtures::BUY_AMOUNT_OFFSET] {
        let intent = sample_intent(owner.pubkey());
        // A zero amount can't be built through the NonZeroU64-typed
        // OrderIntent, so we change the bytes by hand.
        let mut encoded: [u8; EncodedOrderIntent::SIZE] =
            (&EncodedOrderIntent::from(&intent)).into();
        encoded[offset..offset + 8].fill(0);
        let (pda, _bump) = find_order_pda(&program_id, &hash_bytes(&encoded));

        let ix = CreateOrder {
            program_id,
            owner: owner.pubkey(),
            created_by: owner.pubkey(),
            order_pda: pda,
            intent_bytes: encoded,
            state_pda: None,
        };
        let tx = signed_tx(&svm, &owner, &owner, ix);
        assert_eq!(
            svm.send_transaction(tx).map_err(|e| e.err).err(),
            Some(TransactionError::InstructionError(
                0,
                SettlementError::ZeroOrderAmount.into(),
            )),
        );
        assert!(
            svm.get_account(&pda).is_none(),
            "no order PDA may be left behind by a rejected creation"
        );
    }
}

/// Orders owned by the settlement state PDA, created by the
/// settlement-owned-order authority to sell the fees that accumulate in the
/// buffer accounts. Settling such an order is covered in
/// `settle_settlement_owned_order.rs`.
mod settlement_owned {
    use crate::common::{
        assert_instruction_error, order::sample_intent, send_with_signers, setup_init,
        unique_keypair,
    };
    use cow_settlement_client::instruction::{
        CreateOrder as ClientCreateOrder, CreateSettlementOwnedOrder,
    };

    use solana_sdk::program_error::ProgramError;

    use super::*;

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
            "the order must be owned by the state PDA"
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
    fn rejects_an_order_owned_by_the_state_pda_without_the_state_pda_account() {
        let (mut svm, params) = setup_init();
        let intent = sample_intent(params.state_pda, 0);

        // The plain builder doesn't append the state PDA, so the program can't
        // look up the settlement-owned-order authority.
        let ix = ClientCreateOrder {
            program_id: params.program_id,
            owner: params.settlement_owned_order.pubkey(),
            created_by: params.payer.pubkey(),
            intent: &intent,
        };
        let result = send_with_signers(
            &mut svm,
            &params.payer,
            &[&params.settlement_owned_order],
            &[ix.into()],
        );
        // The runtime maps the handler's error to a deprecated
        // `InstructionError` variant, so go through its code rather than
        // naming the variant.
        assert_instruction_error(
            result,
            InstructionError::from(u64::from(ProgramError::NotEnoughAccountKeys)),
        );
    }

    #[test]
    fn the_authority_cannot_create_an_order_for_another_owner() {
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
}
