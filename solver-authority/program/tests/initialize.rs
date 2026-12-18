use cow_solver_authority_client::cow_solver_authority_interface::{
    data::state::WIDTH_STATE,
    instruction::initialize::{Initialize as InitializeRaw, INITIALIZER},
    pda::state::{find_state_pda, STATE_PDA_SEEDS},
};
use cow_solver_authority_client::instruction::Initialize;
use cow_solver_authority_client::pda::state::DecodedStateAccount;
use litesvm::LiteSVM;
use solana_sdk::{
    instruction::{Instruction, InstructionError},
    message::Message,
    pubkey::Pubkey,
    signature::Signer,
    transaction::Transaction,
};
use test_fixtures::pda;
use test_svm::util::{
    account::{assert_rent_exempt, lamports},
    keys::unique_pubkey,
    transaction::{assert_instruction_error, assert_rejected_as_noncanonical_pda},
};

mod common;

use crate::common::benchmark::{send_transaction_metered, BenchLabel};

/// An `Initialize` against `program_id` that creates `state_pda`, built with
/// the lower-level interface builder so the state PDA can be deliberately
/// wrong.
fn initialize_at(svm: &LiteSVM, program_id: Pubkey, state_pda: Pubkey) -> Transaction {
    let ix = InitializeRaw {
        program_id,
        payer: INITIALIZER,
        state_pda,
        authority: unique_pubkey(),
    };
    common::initializer_tx(svm, ix)
}

#[test]
fn happy_path_initializes_state_pda_with_expected_data() {
    let (mut svm, program_id, _) = common::setup();
    svm = svm.with_sigverify(false);

    let authority = unique_pubkey();
    let ix = Initialize {
        program_id,
        payer: INITIALIZER,
        authority,
    };
    let tx = common::initializer_tx(&svm, ix);
    send_transaction_metered(&mut svm, tx, BenchLabel::Initialize)
        .expect("initialize should succeed");

    let (state_pda, _) = find_state_pda(&program_id);
    let account = svm
        .get_account(&state_pda)
        .expect("state PDA should exist after initialize");
    assert_eq!(
        account.owner, program_id,
        "state PDA must be owned by the solver authority program"
    );
    assert_eq!(
        DecodedStateAccount::try_from(&account.data[..]),
        Ok(DecodedStateAccount { authority }),
        "state PDA body must record the authority"
    );
    assert_rent_exempt(&svm, &account);
}

#[test]
fn initializes_state_pda_when_address_is_prefunded() {
    let (mut svm, program_id, _) = common::setup();
    svm = svm.with_sigverify(false);
    let (state_pda, _) = find_state_pda(&program_id);

    // The smallest balance an account can actually hold, a smaller balance
    // would be rejected by the runtime.
    let stray_balance = svm.minimum_balance_for_rent_exemption(0);
    svm.airdrop(&state_pda, stray_balance)
        .expect("pre-funding the PDA address should succeed");

    let ix = Initialize {
        program_id,
        payer: INITIALIZER,
        authority: unique_pubkey(),
    };
    let tx = common::initializer_tx(&svm, ix);
    svm.send_transaction(tx)
        .expect("creation must succeed even when the address is pre-funded");

    let created = svm
        .get_account(&state_pda)
        .expect("state PDA should exist after creation");
    assert_rent_exempt(&svm, &created);
}

#[test]
fn initializer_funds_the_rent_while_another_account_pays_the_fee() {
    let (mut svm, program_id, fee_payer) = common::setup();
    svm = svm.with_sigverify(false);

    let initializer_before = lamports(&svm, &INITIALIZER);

    let ix = Initialize {
        program_id,
        payer: INITIALIZER,
        authority: unique_pubkey(),
    };
    let blockhash = svm.latest_blockhash();
    let message = Message::new_with_blockhash(&[ix.into()], Some(&fee_payer.pubkey()), &blockhash);
    let mut tx = Transaction::new_unsigned(message);
    tx.partial_sign(&[&fee_payer], blockhash);
    svm.send_transaction(tx).expect("initialize should succeed");

    assert_eq!(
        lamports(&svm, &INITIALIZER),
        initializer_before - svm.minimum_balance_for_rent_exemption(WIDTH_STATE),
        "initializer should have paid exactly the state PDA's rent",
    );
}

#[test]
fn rejects_a_payer_other_than_the_initializer() {
    let (mut svm, program_id, payer) = common::setup();

    let ix = Initialize {
        program_id,
        payer: payer.pubkey(),
        authority: unique_pubkey(),
    };
    let tx = common::signed_tx(&svm, &payer, &payer, ix);

    assert_instruction_error(
        svm.send_transaction(tx).map_err(|meta| meta.err),
        InstructionError::MissingRequiredSignature,
    );
    assert!(svm.get_account(&find_state_pda(&program_id).0).is_none());
}

#[test]
fn rejects_the_initializer_as_a_nonsigner() {
    let (mut svm, program_id, payer) = common::setup();

    let mut ix: Instruction = Initialize {
        program_id,
        payer: INITIALIZER,
        authority: unique_pubkey(),
    }
    .into();
    ix.accounts[0].is_signer = false;
    let tx = common::signed_tx(&svm, &payer, &payer, ix);

    assert_instruction_error(
        svm.send_transaction(tx).map_err(|meta| meta.err),
        InstructionError::MissingRequiredSignature,
    );
    assert!(svm.get_account(&find_state_pda(&program_id).0).is_none());
}

#[test]
fn rejects_arbitrary_wrong_state_pda() {
    let (mut svm, program_id, _) = common::setup();
    svm = svm.with_sigverify(false);

    let wrong_pda = unique_pubkey();
    let tx = initialize_at(&svm, program_id, wrong_pda);

    assert_rejected_as_noncanonical_pda(&mut svm, tx, &wrong_pda);
}

#[test]
fn rejects_the_state_pda_of_a_non_canonical_bump() {
    let (mut svm, program_id, _) = common::setup();
    svm = svm.with_sigverify(false);

    let (_, noncanonical_pda) = pda::find_noncanonical(&program_id, STATE_PDA_SEEDS);
    let tx = initialize_at(&svm, program_id, noncanonical_pda);

    assert_rejected_as_noncanonical_pda(&mut svm, tx, &noncanonical_pda);
}

#[test]
fn rejects_initializing_twice() {
    let (mut svm, program_id, _) = common::setup();
    svm = svm.with_sigverify(false);
    let (state_pda, _) = find_state_pda(&program_id);

    let initialize = |svm: &LiteSVM| {
        let ix = Initialize {
            program_id,
            payer: INITIALIZER,
            authority: unique_pubkey(),
        };
        common::initializer_tx(svm, ix)
    };

    let tx = initialize(&svm);
    svm.send_transaction(tx)
        .expect("first initialize should succeed");
    let before = svm
        .get_account(&state_pda)
        .expect("state PDA should exist after the first initialize");

    svm.expire_blockhash();
    let tx = initialize(&svm);
    assert_instruction_error(
        svm.send_transaction(tx).map_err(|meta| meta.err),
        InstructionError::AccountAlreadyInitialized,
    );

    assert_eq!(
        svm.get_account(&state_pda),
        Some(before),
        "the second initialize must not modify the state PDA"
    );
}
