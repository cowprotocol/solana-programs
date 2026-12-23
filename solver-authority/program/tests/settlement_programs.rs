//! The solver authority program calls whichever settlement program it's given,
//! so one state PDA can be the solver authority of several settlement programs.

use cow_solver_authority_client::cow_solver_authority_interface::{
    data::delegate::fixtures::ADD_ONLY, instruction::add_solver::SYSTEM_PROGRAM_ID,
};
use solana_sdk::{instruction::Instruction, signature::Signer};
use test_svm::util::{
    instruction::replace_first_matching_account, keys::unique_pubkey, settlement_impostor,
    transaction::send,
};

use crate::common::settlement::{
    addition, deploy_settlement, hand_over_solver_authority, is_solver, setup_with_delegate, BARN,
};

mod common;

#[test]
fn adds_solvers_to_two_settlement_programs() {
    let (svm, params, prod, delegate) = setup_with_delegate(ADD_ONLY);
    let (mut svm, barn) = deploy_settlement(svm, &BARN);
    hand_over_solver_authority(&mut svm, &barn, &params.payer, &params.state_pda);
    let prod_solver = unique_pubkey();
    let barn_solver = unique_pubkey();

    send(
        &mut svm,
        &params.payer,
        &[&delegate],
        [
            addition(&params, &prod, &delegate.pubkey(), &prod_solver),
            addition(&params, &barn, &delegate.pubkey(), &barn_solver),
        ],
    )
    .expect("adding the solvers should succeed");

    assert!(is_solver(&svm, &prod, &prod_solver));
    assert!(!is_solver(&svm, &prod, &barn_solver));
    assert!(is_solver(&svm, &barn, &barn_solver));
    assert!(!is_solver(&svm, &barn, &prod_solver));
}

// Any program is accepted as the settlement program, and the state PDA's
// signature carries over into the calls it makes. A program of the delegate's
// choosing can then remove a solver, though the delegate may only add them.
// The system program account isn't checked either, so the delegate passes the
// real settlement program there, which the impostor needs among its accounts to
// call it.
#[test]
fn a_delegate_that_can_only_add_removes_a_solver_through_another_program() {
    let (mut svm, params, settlement, delegate) = setup_with_delegate(ADD_ONLY);
    let solver = unique_pubkey();
    send(
        &mut svm,
        &params.payer,
        &[&delegate],
        [addition(&params, &settlement, &delegate.pubkey(), &solver)],
    )
    .expect("adding the solver should succeed");
    assert!(is_solver(&svm, &settlement, &solver));

    let impostor = settlement_impostor::setup(&mut svm);
    let mut ix = addition(&params, &settlement, &delegate.pubkey(), &solver);
    ix.settlement_program = impostor;
    let mut ix: Instruction = ix.into();
    replace_first_matching_account(&mut ix, &SYSTEM_PROGRAM_ID, settlement.program_id);
    send(&mut svm, &params.payer, &[&delegate], [ix])
        .expect("the impostor's removal should succeed");

    assert!(!is_solver(&svm, &settlement, &solver));
}
