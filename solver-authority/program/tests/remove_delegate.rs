use cow_solver_authority_client::cow_solver_authority_interface::{
    data::{
        delegate::{fixtures::delegate_account_bytes, DelegateAccount, Permissions},
        state::{fixtures::state_account_bytes, StateInitArgs},
    },
    instruction::remove_delegate::RemoveDelegate as RemoveDelegateRaw,
    pda::delegate::find_delegate_pda,
};
use cow_solver_authority_client::instruction::{AddDelegate, RemoveDelegate};
use solana_sdk::{
    instruction::{Instruction, InstructionError},
    pubkey::Pubkey,
    signature::Signer,
};
use test_svm::util::{
    account::{assert_rent_exempt, create_account, lamports},
    instruction::strip_signer,
    keys::{unique_keypair, unique_pubkey},
    transaction::{assert_instruction_error, send, signed_tx},
};

use crate::common::{
    benchmark::{send_transaction_metered, BenchLabel},
    delegate::{add_delegate, ADD_ONLY},
    setup_init, InitializedParams,
};

mod common;

/// A valid removal of `delegate` by the authority, sending the rent to a fresh
/// recipient. Tests change single fields to make it invalid.
fn removal(params: &InitializedParams, delegate: &Pubkey) -> RemoveDelegateRaw {
    RemoveDelegateRaw {
        program_id: params.program_id,
        authority: params.authority.pubkey(),
        rent_recipient: unique_pubkey(),
        state_pda: params.state_pda,
        delegate_pda: find_delegate_pda(&params.program_id, delegate).0,
        delegate: *delegate,
    }
}

#[test]
fn removes_a_delegate() {
    let (mut svm, params) = setup_init();
    let delegate = unique_pubkey();
    add_delegate(&mut svm, &params, &delegate, ADD_ONLY).expect("adding should succeed");
    let (delegate_pda, _) = find_delegate_pda(&params.program_id, &delegate);
    let rent = lamports(&svm, &delegate_pda);
    let rent_recipient = unique_pubkey();

    let ix = RemoveDelegate {
        program_id: params.program_id,
        authority: params.authority.pubkey(),
        rent_recipient,
        delegate,
    };
    let tx = signed_tx(&svm, &params.payer, &[&params.authority], [ix]);
    send_transaction_metered(&mut svm, tx, BenchLabel::RemoveDelegate)
        .expect("removing should succeed");

    assert!(svm.get_account(&delegate_pda).is_none());
    assert_eq!(lamports(&svm, &rent_recipient), rent);
}

#[test]
fn removes_a_delegate_with_no_permissions() {
    let (mut svm, params) = setup_init();
    let delegate = unique_pubkey();
    let no_permissions = Permissions {
        can_add: false,
        can_remove: false,
    };
    add_delegate(&mut svm, &params, &delegate, no_permissions).expect("adding should succeed");
    let ix = removal(&params, &delegate);
    let delegate_pda = ix.delegate_pda;

    send(&mut svm, &params.payer, &[&params.authority], [ix]).expect("removing should succeed");

    assert!(svm.get_account(&delegate_pda).is_none());
}

#[test]
fn adds_the_rent_to_the_recipient_balance() {
    let (mut svm, params) = setup_init();
    let delegate = unique_pubkey();
    add_delegate(&mut svm, &params, &delegate, ADD_ONLY).expect("adding should succeed");
    let ix = removal(&params, &delegate);
    let rent = lamports(&svm, &ix.delegate_pda);
    let initial_balance = 1_333_337;
    svm.airdrop(&ix.rent_recipient, initial_balance)
        .expect("airdrop to the rent recipient should succeed");
    let rent_recipient = ix.rent_recipient;

    send(&mut svm, &params.payer, &[&params.authority], [ix]).expect("removing should succeed");

    assert_eq!(lamports(&svm, &rent_recipient), initial_balance + rent);
}

// Crediting the PDA's own lamports to itself and then closing it would destroy
// them, so the runtime's lamport balance check rejects it.
#[test]
fn rejects_the_delegate_pda_as_rent_recipient() {
    let (mut svm, params) = setup_init();
    let delegate = unique_pubkey();
    add_delegate(&mut svm, &params, &delegate, ADD_ONLY).expect("adding should succeed");
    let mut ix = removal(&params, &delegate);
    ix.rent_recipient = ix.delegate_pda;
    let delegate_pda = ix.delegate_pda;

    assert_instruction_error(
        send(&mut svm, &params.payer, &[&params.authority], [ix]),
        InstructionError::UnbalancedInstruction,
    );
    assert!(svm.get_account(&delegate_pda).is_some());
}

#[test]
fn a_removed_delegate_can_be_added_again() {
    let (mut svm, params) = setup_init();
    let delegate = unique_pubkey();
    add_delegate(&mut svm, &params, &delegate, ADD_ONLY).expect("adding should succeed");
    send(
        &mut svm,
        &params.payer,
        &[&params.authority],
        [removal(&params, &delegate)],
    )
    .expect("removing should succeed");

    svm.expire_blockhash();
    add_delegate(
        &mut svm,
        &params,
        &delegate,
        Permissions {
            can_add: false,
            can_remove: true,
        },
    )
    .expect("adding again should succeed");
}

// There's no instruction to change a delegate's permissions: the authority
// removes the delegate and adds it again, possibly in a single transaction.
// The second instruction then creates the PDA right after the first closed it.
#[test]
fn a_delegate_can_be_removed_and_added_again_in_one_transaction() {
    let (mut svm, params) = setup_init();
    let delegate = unique_pubkey();
    let old_permissions = Permissions {
        can_add: true,
        can_remove: false,
    };
    let new_permissions = Permissions {
        can_add: false,
        can_remove: true,
    };
    assert_ne!(old_permissions, new_permissions);
    add_delegate(&mut svm, &params, &delegate, old_permissions).expect("adding should succeed");
    let (delegate_pda, _) = find_delegate_pda(&params.program_id, &delegate);
    let rent = lamports(&svm, &delegate_pda);
    let rent_recipient = unique_pubkey();

    let remove: Instruction = RemoveDelegate {
        program_id: params.program_id,
        authority: params.authority.pubkey(),
        rent_recipient,
        delegate,
    }
    .into();
    let add: Instruction = AddDelegate {
        program_id: params.program_id,
        authority: params.authority.pubkey(),
        payer: params.payer.pubkey(),
        delegate,
        permissions: new_permissions.clone(),
    }
    .into();
    send(&mut svm, &params.payer, &[&params.authority], [remove, add])
        .expect("removing and adding again should succeed");

    let account = svm
        .get_account(&delegate_pda)
        .expect("delegate PDA should exist");
    assert_eq!(
        DelegateAccount::try_from(&account.data[..]),
        Ok(DelegateAccount {
            delegate,
            permissions: new_permissions,
        }),
    );
    assert_eq!(account.owner, params.program_id);
    assert_rent_exempt(&svm, &account);
    assert_eq!(lamports(&svm, &rent_recipient), rent);
}

#[test]
fn rejects_a_delegate_that_doesnt_match_the_delegate_pda() {
    let (mut svm, params) = setup_init();
    let delegate = unique_pubkey();
    let other_delegate = unique_pubkey();
    add_delegate(&mut svm, &params, &delegate, ADD_ONLY).expect("adding should succeed");
    add_delegate(&mut svm, &params, &other_delegate, ADD_ONLY).expect("adding should succeed");
    let mut ix = removal(&params, &delegate);
    ix.delegate = other_delegate;
    let delegate_pda = ix.delegate_pda;

    assert_instruction_error(
        send(&mut svm, &params.payer, &[&params.authority], [ix]),
        InstructionError::InvalidArgument,
    );
    assert!(svm.get_account(&delegate_pda).is_some());
}

#[test]
fn rejects_a_signer_other_than_the_authority() {
    let (mut svm, params) = setup_init();
    let delegate = unique_pubkey();
    add_delegate(&mut svm, &params, &delegate, ADD_ONLY).expect("adding should succeed");
    let impostor = unique_keypair();
    let mut ix = removal(&params, &delegate);
    ix.authority = impostor.pubkey();

    assert_instruction_error(
        send(&mut svm, &params.payer, &[&impostor], [ix]),
        InstructionError::IncorrectAuthority,
    );
    let (delegate_pda, _) = find_delegate_pda(&params.program_id, &delegate);
    assert!(svm.get_account(&delegate_pda).is_some());
}

#[test]
fn authority_must_sign_the_transaction() {
    let (mut svm, params) = setup_init();
    let delegate = unique_pubkey();
    add_delegate(&mut svm, &params, &delegate, ADD_ONLY).expect("adding should succeed");
    let mut ix: Instruction = removal(&params, &delegate).into();
    strip_signer(&mut ix, &params.authority.pubkey());

    assert_instruction_error(
        send(&mut svm, &params.payer, &[], [ix]),
        InstructionError::MissingRequiredSignature,
    );
    let (delegate_pda, _) = find_delegate_pda(&params.program_id, &delegate);
    assert!(svm.get_account(&delegate_pda).is_some());
}

#[test]
fn removing_a_missing_delegate_fails() {
    let (mut svm, params) = setup_init();

    // The PDA doesn't exist, so it isn't owned by the program.
    assert_instruction_error(
        send(
            &mut svm,
            &params.payer,
            &[&params.authority],
            [removal(&params, &unique_pubkey())],
        ),
        InstructionError::InvalidAccountOwner,
    );
}

#[test]
fn rejects_a_forged_delegate_not_owned_by_the_program() {
    let (mut svm, params) = setup_init();
    let delegate = unique_pubkey();
    let forged = create_account(
        &mut svm,
        &unique_pubkey(),
        &delegate_account_bytes(&DelegateAccount {
            delegate,
            permissions: ADD_ONLY,
        }),
    );

    let mut ix = removal(&params, &delegate);
    ix.delegate_pda = forged;

    assert_instruction_error(
        send(&mut svm, &params.payer, &[&params.authority], [ix]),
        InstructionError::InvalidAccountOwner,
    );
}

#[test]
fn rejects_a_program_account_that_isnt_a_delegate() {
    let (mut svm, params) = setup_init();

    // The state PDA is owned by the program but carries the state
    // discriminator.
    let mut ix = removal(&params, &unique_pubkey());
    ix.delegate_pda = params.state_pda;

    assert_instruction_error(
        send(&mut svm, &params.payer, &[&params.authority], [ix]),
        InstructionError::InvalidAccountData,
    );
    assert!(svm.get_account(&params.state_pda).is_some());
}

#[test]
fn rejects_a_forged_state_not_owned_by_the_program() {
    let (mut svm, params) = setup_init();
    let delegate = unique_pubkey();
    add_delegate(&mut svm, &params, &delegate, ADD_ONLY).expect("adding should succeed");
    let impostor = unique_keypair();
    let forged_state = create_account(
        &mut svm,
        &unique_pubkey(),
        &state_account_bytes(&StateInitArgs {
            authority: impostor.pubkey(),
        }),
    );

    let mut ix = removal(&params, &delegate);
    ix.authority = impostor.pubkey();
    ix.state_pda = forged_state;

    assert_instruction_error(
        send(&mut svm, &params.payer, &[&impostor], [ix]),
        InstructionError::InvalidAccountOwner,
    );
    let (delegate_pda, _) = find_delegate_pda(&params.program_id, &delegate);
    assert!(svm.get_account(&delegate_pda).is_some());
}

#[test]
fn rejects_a_program_account_that_isnt_the_state() {
    let (mut svm, params) = setup_init();
    let delegate = unique_pubkey();
    add_delegate(&mut svm, &params, &delegate, ADD_ONLY).expect("adding should succeed");

    // An account owned by the program but that's not the state PDA.
    let faux_state_pda = unique_pubkey();
    add_delegate(&mut svm, &params, &faux_state_pda, ADD_ONLY).expect("adding should succeed");
    let (other_delegate_pda, _) = find_delegate_pda(&params.program_id, &faux_state_pda);

    let mut ix = removal(&params, &delegate);
    ix.state_pda = other_delegate_pda;

    assert_instruction_error(
        send(&mut svm, &params.payer, &[&params.authority], [ix]),
        InstructionError::InvalidAccountData,
    );
    let (delegate_pda, _) = find_delegate_pda(&params.program_id, &delegate);
    assert!(svm.get_account(&delegate_pda).is_some());
}
