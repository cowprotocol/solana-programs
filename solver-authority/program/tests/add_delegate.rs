use cow_solver_authority_client::cow_solver_authority_interface::{
    data::{
        delegate::Permissions,
        state::{fixtures::state_account_bytes, StateInitArgs},
    },
    instruction::add_delegate::AddDelegate as AddDelegateRaw,
    pda::delegate::find_delegate_pda,
};
use cow_solver_authority_client::instruction::AddDelegate;
use cow_solver_authority_client::pda::delegate::DecodedDelegateAccount;
use litesvm::LiteSVM;
use solana_sdk::{
    account::Account,
    instruction::{Instruction, InstructionError},
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    transaction::TransactionError,
};
use test_svm::util::{
    account::{assert_rent_exempt, create_account},
    instruction::strip_signer,
    keys::{unique_keypair, unique_pubkey},
    transaction::assert_instruction_error,
};

use crate::common::{
    benchmark::{send_transaction_metered, BenchLabel},
    delegate::{add_delegate, add_delegate_tx, ADD_ONLY},
    setup_init, signed_tx, InitializedParams,
};

mod common;

fn read_delegate_account(
    svm: &LiteSVM,
    params: &InitializedParams,
    delegate: &Pubkey,
) -> (Account, DecodedDelegateAccount) {
    let (delegate_pda, _) = find_delegate_pda(&params.program_id, delegate);
    let account = svm
        .get_account(&delegate_pda)
        .expect("delegate PDA should exist");
    let decoded = DecodedDelegateAccount::try_from(&account.data[..])
        .expect("delegate PDA should be a valid delegate account");
    (account, decoded)
}

#[test]
fn adds_a_delegate() {
    let (mut svm, params) = setup_init();
    let delegate = unique_pubkey();
    let permissions = Permissions {
        can_add: true,
        can_remove: true,
    };

    let tx = add_delegate_tx(&svm, &params, &delegate, permissions.clone());
    send_transaction_metered(&mut svm, tx, BenchLabel::AddDelegate)
        .expect("adding a delegate should succeed");

    let (account, decoded) = read_delegate_account(&svm, &params, &delegate);
    assert_eq!(
        decoded,
        DecodedDelegateAccount {
            delegate,
            permissions,
        }
    );
    assert_eq!(account.owner, params.program_id);
    assert_rent_exempt(&svm, &account);
}

#[test]
fn adds_a_delegate_with_no_permissions() {
    let (mut svm, params) = setup_init();
    let delegate = unique_pubkey();
    let no_permissions = Permissions {
        can_add: false,
        can_remove: false,
    };

    add_delegate(&mut svm, &params, &delegate, no_permissions.clone())
        .expect("adding a delegate should succeed");

    let (_, decoded) = read_delegate_account(&svm, &params, &delegate);
    assert_eq!(decoded.permissions, no_permissions);
}

#[test]
fn adding_an_existing_delegate_fails() {
    let (mut svm, params) = setup_init();
    let delegate = unique_pubkey();
    add_delegate(&mut svm, &params, &delegate, ADD_ONLY).expect("first add should succeed");

    svm.expire_blockhash();
    let other_permissions = Permissions {
        can_add: false,
        can_remove: true,
    };
    assert_instruction_error(
        add_delegate(&mut svm, &params, &delegate, other_permissions),
        InstructionError::AccountAlreadyInitialized,
    );
    let (_, decoded) = read_delegate_account(&svm, &params, &delegate);
    assert_eq!(decoded.permissions, ADD_ONLY);
}

#[test]
fn rejects_a_signer_other_than_the_authority() {
    let (mut svm, params) = setup_init();
    let impostor = unique_keypair();
    let delegate = unique_pubkey();

    let ix = AddDelegate {
        program_id: params.program_id,
        authority: impostor.pubkey(),
        payer: params.payer.pubkey(),
        delegate,
        permissions: ADD_ONLY,
    };
    let tx = signed_tx(&svm, &params.payer, &impostor, ix);
    assert_instruction_error(
        svm.send_transaction(tx).map_err(|meta| meta.err),
        InstructionError::IncorrectAuthority,
    );
    let (delegate_pda, _) = find_delegate_pda(&params.program_id, &delegate);
    assert!(svm.get_account(&delegate_pda).is_none());
}

#[test]
fn authority_must_sign_the_transaction() {
    let (mut svm, params) = setup_init();

    let mut ix: Instruction = AddDelegate {
        program_id: params.program_id,
        authority: params.authority.pubkey(),
        payer: params.payer.pubkey(),
        delegate: unique_pubkey(),
        permissions: ADD_ONLY,
    }
    .into();
    strip_signer(&mut ix, &params.authority.pubkey());
    let tx = signed_tx(&svm, &params.payer, &params.payer, ix);

    assert_instruction_error(
        svm.send_transaction(tx).map_err(|meta| meta.err),
        InstructionError::MissingRequiredSignature,
    );
}

#[test]
fn rejects_the_pda_of_another_delegate() {
    let (mut svm, params) = setup_init();
    let (other_delegate_pda, _) = find_delegate_pda(&params.program_id, &unique_pubkey());

    let ix = AddDelegateRaw {
        program_id: params.program_id,
        authority: params.authority.pubkey(),
        payer: params.payer.pubkey(),
        state_pda: params.state_pda,
        delegate_pda: other_delegate_pda,
        delegate: unique_pubkey(),
        permissions: ADD_ONLY,
    };
    let tx = signed_tx(&svm, &params.payer, &params.authority, ix);

    // The runtime grants the PDA signature only for the address the seeds
    // derive, so `CreateAccount` fails for any other address.
    assert_instruction_error(
        svm.send_transaction(tx).map_err(|meta| meta.err),
        InstructionError::PrivilegeEscalation,
    );
    assert!(svm.get_account(&other_delegate_pda).is_none());
}

#[test]
fn rejects_invalid_permissions() {
    let (mut svm, params) = setup_init();

    let mut ix: Instruction = AddDelegate {
        program_id: params.program_id,
        authority: params.authority.pubkey(),
        payer: params.payer.pubkey(),
        delegate: unique_pubkey(),
        permissions: ADD_ONLY,
    }
    .into();
    // Data: discriminator, can_add, can_remove. A permission byte is 0 or 1.
    const CAN_ADD_OFFSET: usize = 1;
    ix.data[CAN_ADD_OFFSET] = 0x02;
    let tx = signed_tx(&svm, &params.payer, &params.authority, ix);

    assert_instruction_error(
        svm.send_transaction(tx).map_err(|meta| meta.err),
        InstructionError::InvalidInstructionData,
    );
}

/// An `AddDelegate` of a fresh delegate signed by `authority`, pointed at
/// `state_pda` instead of the state PDA. Returns the delegate's PDA with the
/// transaction result.
fn add_with_state_at(
    svm: &mut LiteSVM,
    params: &InitializedParams,
    authority: &Keypair,
    state_pda: Pubkey,
) -> (Pubkey, Result<(), TransactionError>) {
    let delegate = unique_pubkey();
    let (delegate_pda, _) = find_delegate_pda(&params.program_id, &delegate);
    let ix = AddDelegateRaw {
        program_id: params.program_id,
        authority: authority.pubkey(),
        payer: params.payer.pubkey(),
        state_pda,
        delegate_pda,
        delegate,
        permissions: ADD_ONLY,
    };
    let tx = signed_tx(svm, &params.payer, authority, ix);
    let result = svm
        .send_transaction(tx)
        .map(|_| ())
        .map_err(|meta| meta.err);
    (delegate_pda, result)
}

#[test]
fn rejects_a_forged_state_not_owned_by_the_program() {
    let (mut svm, params) = setup_init();
    let impostor = unique_keypair();
    let forged_state = create_account(
        &mut svm,
        &unique_pubkey(),
        &state_account_bytes(&StateInitArgs {
            authority: impostor.pubkey(),
        }),
    );

    let (delegate_pda, result) = add_with_state_at(&mut svm, &params, &impostor, forged_state);

    assert_instruction_error(result, InstructionError::InvalidAccountOwner);
    assert!(svm.get_account(&delegate_pda).is_none());
}

#[test]
fn rejects_a_program_account_that_isnt_the_state() {
    let (mut svm, params) = setup_init();
    let existing_delegate = unique_pubkey();
    add_delegate(&mut svm, &params, &existing_delegate, ADD_ONLY).expect("adding should succeed");
    let (existing_delegate_pda, _) = find_delegate_pda(&params.program_id, &existing_delegate);

    // The delegate PDA is owned by the program but carries the delegate
    // discriminator.
    let (delegate_pda, result) =
        add_with_state_at(&mut svm, &params, &params.authority, existing_delegate_pda);

    assert_instruction_error(result, InstructionError::InvalidAccountData);
    assert!(svm.get_account(&delegate_pda).is_none());
}
