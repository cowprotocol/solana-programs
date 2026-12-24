use cow_settlement_interface::SettlementError;
use cow_solver_authority::settlement::SETTLEMENT_PROGRAM_ID;
use cow_solver_authority_client::cow_solver_authority_interface::{
    data::delegate::{
        fixtures::{ADD_ONLY, ALL_PERMISSIONS, NO_PERMISSIONS, REMOVE_ONLY},
        Permissions,
    },
    instruction::remove_solver::RemoveSolver as RemoveSolverRaw,
    pda::delegate::find_delegate_pda,
    SolverAuthorityError,
};
use cow_solver_authority_client::instruction::{AddSolver, RemoveDelegate, RemoveSolver};
use litesvm::LiteSVM;
use solana_sdk::{
    instruction::{Instruction, InstructionError},
    pubkey::Pubkey,
    signature::{Keypair, Signer},
};
use test_svm::util::{
    account::lamports,
    instruction::strip_signer,
    keys::{unique_keypair, unique_pubkey},
    transaction::{assert_instruction_error, send, signed_tx},
};

use crate::common::{
    benchmark::{send_transaction_metered, BenchLabel},
    delegate::add_delegate,
    settlement::{hand_over_solver_authority, is_solver, setup_with_delegate, SettlementParams},
    InitializedParams,
};

mod common;

/// [`setup_with_delegate`], with a fresh `solver` already added to the
/// settlement program by another delegate, allowed only to add solvers.
fn setup_with_solver(
    permissions: Permissions,
) -> (
    LiteSVM,
    InitializedParams,
    SettlementParams,
    Keypair,
    Pubkey,
) {
    let (mut svm, params, settlement, delegate) = setup_with_delegate(permissions);
    let adder = unique_keypair();
    add_delegate(&mut svm, &params, &adder.pubkey(), ADD_ONLY)
        .expect("adding the adder delegate should succeed");
    let solver = unique_pubkey();
    send(
        &mut svm,
        &params.payer,
        &[&adder],
        [AddSolver {
            program_id: params.program_id,
            settlement_program: SETTLEMENT_PROGRAM_ID,
            delegate: adder.pubkey(),
            payer: params.payer.pubkey(),
            solver,
        }],
    )
    .expect("adding the solver should succeed");
    (svm, params, settlement, delegate, solver)
}

/// A valid removal of `solver` by `delegate`, sending the freed rent to the
/// test payer. Tests change single fields to make it invalid.
fn removal(
    params: &InitializedParams,
    settlement: &SettlementParams,
    delegate: &Pubkey,
    solver: &Pubkey,
) -> RemoveSolverRaw {
    RemoveSolverRaw {
        program_id: params.program_id,
        delegate: *delegate,
        rent_recipient: params.payer.pubkey(),
        settlement_state_pda: settlement.state_pda,
        state_pda: params.state_pda,
        delegate_pda: find_delegate_pda(&params.program_id, delegate).0,
        settlement_program: SETTLEMENT_PROGRAM_ID,
        solver: *solver,
    }
}

#[test]
fn removes_a_solver() {
    let (mut svm, params, settlement, delegate, solver) = setup_with_solver(REMOVE_ONLY);

    let ix = RemoveSolver {
        program_id: params.program_id,
        settlement_program: SETTLEMENT_PROGRAM_ID,
        delegate: delegate.pubkey(),
        rent_recipient: params.payer.pubkey(),
        solver,
    };
    let tx = signed_tx(&svm, &params.payer, &[&delegate], [ix]);
    send_transaction_metered(&mut svm, tx, BenchLabel::RemoveSolver)
        .expect("removing the solver should succeed");

    assert!(!is_solver(&svm, &settlement, &solver));
}

#[test]
fn rejects_a_delegate_that_cannot_remove() {
    for permissions in [NO_PERMISSIONS, ADD_ONLY] {
        let (mut svm, params, settlement, delegate, solver) = setup_with_solver(permissions);

        assert_instruction_error(
            send(
                &mut svm,
                &params.payer,
                &[&delegate],
                [removal(&params, &settlement, &delegate.pubkey(), &solver)],
            ),
            SolverAuthorityError::DelegateCannotRemoveSolvers,
        );
        assert!(is_solver(&svm, &settlement, &solver));
    }
}

#[test]
fn rejects_an_unsigned_delegate() {
    let (mut svm, params, settlement, delegate, solver) = setup_with_solver(REMOVE_ONLY);
    let mut ix: Instruction = removal(&params, &settlement, &delegate.pubkey(), &solver).into();
    strip_signer(&mut ix, &delegate.pubkey());

    assert_instruction_error(
        send(&mut svm, &params.payer, &[], [ix]),
        InstructionError::MissingRequiredSignature,
    );
    assert!(is_solver(&svm, &settlement, &solver));
}

#[test]
fn rejects_the_delegate_pda_of_another_delegate() {
    let (mut svm, params, settlement, delegate, solver) = setup_with_solver(REMOVE_ONLY);
    let other_delegate = unique_pubkey();
    add_delegate(&mut svm, &params, &other_delegate, REMOVE_ONLY)
        .expect("adding the other delegate should succeed");
    let mut ix = removal(&params, &settlement, &delegate.pubkey(), &solver);
    ix.delegate_pda = find_delegate_pda(&params.program_id, &other_delegate).0;

    assert_instruction_error(
        send(&mut svm, &params.payer, &[&delegate], [ix]),
        InstructionError::IncorrectAuthority,
    );
    assert!(is_solver(&svm, &settlement, &solver));
}

#[test]
fn rejects_a_removed_delegate() {
    let (mut svm, params, settlement, delegate, solver) = setup_with_solver(REMOVE_ONLY);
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

    assert_instruction_error(
        send(
            &mut svm,
            &params.payer,
            &[&delegate],
            [removal(&params, &settlement, &delegate.pubkey(), &solver)],
        ),
        // The closed delegate PDA is back to being owned by the system program.
        InstructionError::InvalidAccountOwner,
    );
    assert!(is_solver(&svm, &settlement, &solver));
}

#[test]
fn rejects_another_settlement_program() {
    let (mut svm, params, settlement, delegate, solver) = setup_with_solver(REMOVE_ONLY);
    let mut ix = removal(&params, &settlement, &delegate.pubkey(), &solver);
    ix.settlement_program = unique_pubkey();

    assert_instruction_error(
        send(&mut svm, &params.payer, &[&delegate], [ix]),
        InstructionError::IncorrectProgramId,
    );
    assert!(is_solver(&svm, &settlement, &solver));
}

#[test]
fn rejects_a_state_pda_other_than_the_canonical_one() {
    let (mut svm, params, settlement, delegate, solver) = setup_with_solver(REMOVE_ONLY);
    let mut ix = removal(&params, &settlement, &delegate.pubkey(), &solver);
    ix.state_pda = unique_pubkey();

    assert_instruction_error(
        send(&mut svm, &params.payer, &[&delegate], [ix]),
        InstructionError::PrivilegeEscalation,
    );
    assert!(is_solver(&svm, &settlement, &solver));
}

#[test]
fn rejects_a_settlement_state_pda_other_than_the_canonical_one() {
    let (mut svm, params, settlement, delegate, solver) = setup_with_solver(REMOVE_ONLY);
    let mut ix = removal(&params, &settlement, &delegate.pubkey(), &solver);
    ix.settlement_state_pda = unique_pubkey();

    assert_instruction_error(
        send(&mut svm, &params.payer, &[&delegate], [ix]),
        SettlementError::StateAccountMismatch,
    );
    assert!(is_solver(&svm, &settlement, &solver));
}

#[test]
fn fails_if_the_program_does_not_hold_the_solver_authority_role() {
    let (mut svm, params, settlement, delegate, solver) = setup_with_solver(REMOVE_ONLY);
    hand_over_solver_authority(
        &mut svm,
        &settlement.manager,
        &params.payer,
        &unique_pubkey(),
    );

    assert_instruction_error(
        send(
            &mut svm,
            &params.payer,
            &[&delegate],
            [removal(&params, &settlement, &delegate.pubkey(), &solver)],
        ),
        SettlementError::UnauthorizedSolverManagement,
    );
    assert!(is_solver(&svm, &settlement, &solver));
}

#[test]
fn rejects_a_solver_that_isnt_present() {
    let (mut svm, params, settlement, delegate, solver) = setup_with_solver(REMOVE_ONLY);

    assert_instruction_error(
        send(
            &mut svm,
            &params.payer,
            &[&delegate],
            [removal(
                &params,
                &settlement,
                &delegate.pubkey(),
                &unique_pubkey(),
            )],
        ),
        SettlementError::SolverNotFound,
    );
    assert!(is_solver(&svm, &settlement, &solver));
}

#[test]
fn a_delegate_with_both_permissions_can_remove() {
    let (mut svm, params, settlement, delegate, solver) = setup_with_solver(ALL_PERMISSIONS);

    send(
        &mut svm,
        &params.payer,
        &[&delegate],
        [removal(&params, &settlement, &delegate.pubkey(), &solver)],
    )
    .expect("removing the solver should succeed");

    assert!(!is_solver(&svm, &settlement, &solver));
}

#[test]
fn the_rent_recipient_receives_the_freed_rent() {
    let (mut svm, params, settlement, delegate, solver) = setup_with_solver(REMOVE_ONLY);
    let rent_recipient = unique_pubkey();
    let initial_recipient_balance = 1_000_000_000;
    svm.airdrop(&rent_recipient, initial_recipient_balance)
        .expect("airdrop to the rent recipient should succeed");
    let mut ix = removal(&params, &settlement, &delegate.pubkey(), &solver);
    ix.rent_recipient = rent_recipient;
    let initial_state_balance = lamports(&svm, &settlement.state_pda);

    send(&mut svm, &params.payer, &[&delegate], [ix]).expect("removing the solver should succeed");

    let freed = initial_state_balance - lamports(&svm, &settlement.state_pda);
    assert!(
        freed > 0,
        "removing a solver should shrink the settlement state"
    );
    assert_eq!(
        lamports(&svm, &rent_recipient),
        initial_recipient_balance + freed
    );
}
