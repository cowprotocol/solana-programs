use cow_settlement_interface::SettlementError;
use cow_solver_authority::settlement::SETTLEMENT_PROGRAM_ID;
use cow_solver_authority_client::cow_solver_authority_interface::{
    data::delegate::fixtures::{ADD_ONLY, ALL_PERMISSIONS, NO_PERMISSIONS, REMOVE_ONLY},
    instruction::add_solver::{AddSolver as AddSolverRaw, SYSTEM_PROGRAM_ID},
    pda::delegate::find_delegate_pda,
    SolverAuthorityError,
};
use cow_solver_authority_client::instruction::{AddSolver, RemoveDelegate};
use solana_sdk::{
    instruction::{Instruction, InstructionError},
    pubkey::Pubkey,
    signature::Signer,
};
use test_svm::util::{
    account::lamports,
    instruction::{replace_first_matching_account, strip_signer},
    keys::{unique_keypair, unique_pubkey},
    transaction::{assert_instruction_error, send, signed_tx},
};

use crate::common::{
    benchmark::{send_transaction_metered, BenchLabel},
    delegate::add_delegate,
    settlement::{deploy_settlement, is_solver, setup_with_delegate, SettlementParams},
    setup_init, InitializedParams,
};

mod common;

/// A valid addition of `solver` by `delegate`, with the test payer funding it.
/// Tests change single fields to make it invalid.
fn addition(
    params: &InitializedParams,
    settlement: &SettlementParams,
    delegate: &Pubkey,
    solver: &Pubkey,
) -> AddSolverRaw {
    AddSolverRaw {
        program_id: params.program_id,
        delegate: *delegate,
        payer: params.payer.pubkey(),
        settlement_state_pda: settlement.state_pda,
        state_pda: params.state_pda,
        delegate_pda: find_delegate_pda(&params.program_id, delegate).0,
        settlement_program: SETTLEMENT_PROGRAM_ID,
        solver: *solver,
    }
}

#[test]
fn adds_a_solver() {
    let (mut svm, params, settlement, delegate) = setup_with_delegate(ADD_ONLY);
    let solver = unique_pubkey();

    let ix = AddSolver {
        program_id: params.program_id,
        settlement_program: SETTLEMENT_PROGRAM_ID,
        delegate: delegate.pubkey(),
        payer: params.payer.pubkey(),
        solver,
    };
    let tx = signed_tx(&svm, &params.payer, &[&delegate], [ix]);
    send_transaction_metered(&mut svm, tx, BenchLabel::AddSolver)
        .expect("adding the solver should succeed");

    assert!(is_solver(&svm, &settlement, &solver));
}

#[test]
fn rejects_a_delegate_that_cannot_add() {
    for permissions in [NO_PERMISSIONS, REMOVE_ONLY] {
        let (mut svm, params, settlement, delegate) = setup_with_delegate(permissions);
        let solver = unique_pubkey();

        assert_instruction_error(
            send(
                &mut svm,
                &params.payer,
                &[&delegate],
                [addition(&params, &settlement, &delegate.pubkey(), &solver)],
            ),
            SolverAuthorityError::DelegateCannotAddSolvers,
        );
    }
}

#[test]
fn rejects_an_unsigned_delegate() {
    let (mut svm, params, settlement, delegate) = setup_with_delegate(ADD_ONLY);
    let mut ix: Instruction =
        addition(&params, &settlement, &delegate.pubkey(), &unique_pubkey()).into();
    strip_signer(&mut ix, &delegate.pubkey());

    assert_instruction_error(
        send(&mut svm, &params.payer, &[], [ix]),
        InstructionError::MissingRequiredSignature,
    );
}

#[test]
fn rejects_the_delegate_pda_of_another_delegate() {
    let (mut svm, params, settlement, delegate) = setup_with_delegate(ADD_ONLY);
    let other_delegate = unique_pubkey();
    add_delegate(&mut svm, &params, &other_delegate, ADD_ONLY)
        .expect("adding the other delegate should succeed");
    let mut ix = addition(&params, &settlement, &delegate.pubkey(), &unique_pubkey());
    ix.delegate_pda = find_delegate_pda(&params.program_id, &other_delegate).0;

    assert_instruction_error(
        send(&mut svm, &params.payer, &[&delegate], [ix]),
        InstructionError::IncorrectAuthority,
    );
}

#[test]
fn rejects_a_removed_delegate() {
    let (mut svm, params, settlement, delegate) = setup_with_delegate(ADD_ONLY);
    send(
        &mut svm,
        &params.payer,
        &[&params.authority],
        [RemoveDelegate {
            program_id: params.program_id,
            authority: params.authority.pubkey(),
            rent_recipient: unique_pubkey(),
            delegate: delegate.pubkey(),
        }],
    )
    .expect("removing the delegate should succeed");

    // The closed delegate PDA is back to being owned by the system program.
    assert_instruction_error(
        send(
            &mut svm,
            &params.payer,
            &[&delegate],
            [addition(
                &params,
                &settlement,
                &delegate.pubkey(),
                &unique_pubkey(),
            )],
        ),
        InstructionError::InvalidAccountOwner,
    );
}

#[test]
fn rejects_another_settlement_program() {
    let (mut svm, params, settlement, delegate) = setup_with_delegate(ADD_ONLY);
    let mut ix = addition(&params, &settlement, &delegate.pubkey(), &unique_pubkey());
    ix.settlement_program = unique_pubkey();

    assert_instruction_error(
        send(&mut svm, &params.payer, &[&delegate], [ix]),
        InstructionError::IncorrectProgramId,
    );
}

// The program signs for the canonical state PDA only, so the settlement
// program would be handed a solver authority that didn't sign.
#[test]
fn rejects_a_state_pda_other_than_the_canonical_one() {
    let (mut svm, params, settlement, delegate) = setup_with_delegate(ADD_ONLY);
    let mut ix = addition(&params, &settlement, &delegate.pubkey(), &unique_pubkey());
    ix.state_pda = unique_pubkey();

    assert_instruction_error(
        send(&mut svm, &params.payer, &[&delegate], [ix]),
        InstructionError::PrivilegeEscalation,
    );
}

#[test]
fn fails_if_the_program_does_not_hold_the_solver_authority_role() {
    let (svm, params) = setup_init();
    let (mut svm, settlement) = deploy_settlement(svm);
    let delegate = unique_keypair();
    add_delegate(&mut svm, &params, &delegate.pubkey(), ADD_ONLY)
        .expect("adding the delegate should succeed");
    let solver = unique_pubkey();

    assert_instruction_error(
        send(
            &mut svm,
            &params.payer,
            &[&delegate],
            [addition(&params, &settlement, &delegate.pubkey(), &solver)],
        ),
        SettlementError::UnauthorizedSolverManagement,
    );
}

#[test]
fn rejects_an_existing_solver() {
    let (mut svm, params, settlement, delegate) = setup_with_delegate(ADD_ONLY);
    let solver = unique_pubkey();
    send(
        &mut svm,
        &params.payer,
        &[&delegate],
        [addition(&params, &settlement, &delegate.pubkey(), &solver)],
    )
    .expect("adding the solver should succeed");

    svm.expire_blockhash();
    assert_instruction_error(
        send(
            &mut svm,
            &params.payer,
            &[&delegate],
            [addition(&params, &settlement, &delegate.pubkey(), &solver)],
        ),
        SettlementError::SolverAlreadyExists,
    );
}

#[test]
fn a_delegate_with_both_permissions_can_add() {
    let (mut svm, params, settlement, delegate) = setup_with_delegate(ALL_PERMISSIONS);
    let solver = unique_pubkey();

    send(
        &mut svm,
        &params.payer,
        &[&delegate],
        [addition(&params, &settlement, &delegate.pubkey(), &solver)],
    )
    .expect("adding the solver should succeed");

    assert!(is_solver(&svm, &settlement, &solver));
}

// The payer's signature is forwarded to the settlement program, which charges
// it, not the fee payer, for the state's growth.
#[test]
fn the_payer_funds_the_settlement_state_growth() {
    let (mut svm, params, settlement, delegate) = setup_with_delegate(ADD_ONLY);
    let payer = unique_keypair();
    let initial_payer_balance = 1_000_000_000;
    svm.airdrop(&payer.pubkey(), initial_payer_balance)
        .expect("airdrop to the payer should succeed");
    let initial_state_balance = lamports(&svm, &settlement.state_pda);
    let mut ix = addition(&params, &settlement, &delegate.pubkey(), &unique_pubkey());
    ix.payer = payer.pubkey();

    send(&mut svm, &params.payer, &[&delegate, &payer], [ix])
        .expect("adding the solver should succeed");

    let growth = lamports(&svm, &settlement.state_pda) - initial_state_balance;
    assert!(
        growth > 0,
        "adding a solver should grow the settlement state"
    );
    assert_eq!(
        lamports(&svm, &payer.pubkey()),
        initial_payer_balance - growth
    );
}

#[test]
fn rejects_a_settlement_state_pda_other_than_the_canonical_one() {
    let (mut svm, params, settlement, delegate) = setup_with_delegate(ADD_ONLY);
    let mut ix = addition(&params, &settlement, &delegate.pubkey(), &unique_pubkey());
    ix.settlement_state_pda = unique_pubkey();

    assert_instruction_error(
        send(&mut svm, &params.payer, &[&delegate], [ix]),
        SettlementError::StateAccountMismatch,
    );
}

// The settlement program calls the system program to fund the state's growth,
// so it has to be among the accounts it's given.
#[test]
fn rejects_another_account_as_system_program() {
    let (mut svm, params, settlement, delegate) = setup_with_delegate(ADD_ONLY);
    let mut ix: Instruction =
        addition(&params, &settlement, &delegate.pubkey(), &unique_pubkey()).into();
    replace_first_matching_account(&mut ix, &SYSTEM_PROGRAM_ID, unique_pubkey());

    assert_instruction_error(
        send(&mut svm, &params.payer, &[&delegate], [ix]),
        InstructionError::MissingAccount,
    );
}
