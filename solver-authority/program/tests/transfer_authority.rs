use cow_solver_authority_client::cow_solver_authority_interface::{
    data::state::{fixtures::state_account_bytes, StateInitArgs, WIDTH_STATE},
    instruction::transfer_authority::TransferAuthority as TransferAuthorityRaw,
};
use cow_solver_authority_client::instruction::TransferAuthority;
use cow_solver_authority_client::pda::state::DecodedStateAccount;
use litesvm::LiteSVM;
use solana_sdk::{
    instruction::{Instruction, InstructionError},
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    transaction::TransactionError,
};
use test_svm::util::{
    account::create_account,
    keys::{unique_keypair, unique_pubkey},
    transaction::assert_instruction_error,
};

use crate::common::{
    benchmark::{send_transaction_metered, BenchLabel},
    setup_init, signed_tx, InitializedParams,
};

mod common;

/// Index of the authority in the `TransferAuthority` accounts.
const AUTHORITY_INDEX: usize = 0;

fn read_authority(svm: &LiteSVM, state_pda: &Pubkey) -> Pubkey {
    let account = svm
        .get_account(state_pda)
        .expect("state PDA should exist after initialize");
    DecodedStateAccount::try_from(&account.data[..])
        .expect("state PDA should be a valid state account")
        .authority
}

/// A `TransferAuthority` signed by `signer`, handing the authority to
/// `new_authority`.
fn transfer(
    svm: &mut LiteSVM,
    params: &InitializedParams,
    signer: &Keypair,
    new_authority: &Pubkey,
) -> Result<(), TransactionError> {
    let ix = TransferAuthority {
        program_id: params.program_id,
        authority: signer.pubkey(),
        new_authority: *new_authority,
    };
    let tx = signed_tx(svm, &params.payer, signer, ix);
    svm.send_transaction(tx)
        .map(|_| ())
        .map_err(|meta| meta.err)
}

#[test]
fn transfers_the_authority() {
    let (mut svm, params) = setup_init();
    let new_authority = unique_pubkey();

    let ix = TransferAuthority {
        program_id: params.program_id,
        authority: params.authority.pubkey(),
        new_authority,
    };
    let tx = signed_tx(&svm, &params.payer, &params.authority, ix);
    send_transaction_metered(&mut svm, tx, BenchLabel::TransferAuthority)
        .expect("transfer should succeed");

    assert_eq!(read_authority(&svm, &params.state_pda), new_authority);
}

#[test]
fn rejects_a_signer_other_than_the_authority() {
    let (mut svm, params) = setup_init();
    let impostor = unique_keypair();

    assert_instruction_error(
        transfer(&mut svm, &params, &impostor, &impostor.pubkey()),
        InstructionError::IncorrectAuthority,
    );
    assert_eq!(
        read_authority(&svm, &params.state_pda),
        params.authority.pubkey()
    );
}

#[test]
fn authority_must_sign_the_transaction() {
    let (mut svm, params) = setup_init();

    let mut ix: Instruction = TransferAuthority {
        program_id: params.program_id,
        authority: params.authority.pubkey(),
        new_authority: unique_pubkey(),
    }
    .into();
    assert!(
        ix.accounts[AUTHORITY_INDEX].pubkey == params.authority.pubkey()
            && ix.accounts[AUTHORITY_INDEX].is_signer,
        "test sanity check failed: AUTHORITY_INDEX should point to the signing authority"
    );
    ix.accounts[AUTHORITY_INDEX].is_signer = false;
    let tx = signed_tx(&svm, &params.payer, &params.payer, ix);

    assert_instruction_error(
        svm.send_transaction(tx).map_err(|meta| meta.err),
        InstructionError::MissingRequiredSignature,
    );
    assert_eq!(
        read_authority(&svm, &params.state_pda),
        params.authority.pubkey()
    );
}

#[test]
fn cannot_transfer_when_state_pda_is_uninitialized() {
    let (mut svm, program_id, payer) = common::setup();
    let signer = unique_keypair();

    let ix = TransferAuthority {
        program_id,
        authority: signer.pubkey(),
        new_authority: unique_pubkey(),
    };
    let tx = signed_tx(&svm, &payer, &signer, ix);
    assert_instruction_error(
        svm.send_transaction(tx).map_err(|meta| meta.err),
        InstructionError::InvalidAccountOwner,
    );
}

/// A transfer signed by the authority, pointed at `state_pda` instead of the
/// canonical state PDA.
fn transfer_against(
    svm: &mut LiteSVM,
    params: &InitializedParams,
    state_pda: Pubkey,
) -> Result<(), TransactionError> {
    let ix = TransferAuthorityRaw {
        program_id: params.program_id,
        authority: params.authority.pubkey(),
        state_pda,
        new_authority: unique_pubkey(),
    };
    let tx = signed_tx(svm, &params.payer, &params.authority, ix);
    svm.send_transaction(tx)
        .map(|_| ())
        .map_err(|meta| meta.err)
}

#[test]
fn rejects_a_forged_state_not_owned_by_the_program() {
    let (mut svm, params) = setup_init();
    // A valid-looking state naming the signer as authority, but owned by
    // another program.
    let forged = create_account(
        &mut svm,
        &unique_pubkey(),
        &state_account_bytes(&StateInitArgs {
            authority: params.authority.pubkey(),
        }),
    );

    assert_instruction_error(
        transfer_against(&mut svm, &params, forged),
        InstructionError::InvalidAccountOwner,
    );
}

#[test]
fn rejects_a_zero_filled_account_owned_by_the_program() {
    let (mut svm, params) = setup_init();
    // The only kind of account another party can assign to the program: the
    // runtime requires its data to be all zeros.
    let zeroed = create_account(&mut svm, &params.program_id, &[0; WIDTH_STATE]);

    assert_instruction_error(
        transfer_against(&mut svm, &params, zeroed),
        InstructionError::InvalidAccountData,
    );
}
