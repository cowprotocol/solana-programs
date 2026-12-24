//! The intended use of the program, start to finish, in a single test.

use cow_settlement_client::instruction::{
    AddSolver as SettlementAddSolver, BeginSettle, FinalizeSettle,
};
use cow_settlement_interface::SettlementError;
use cow_solver_authority::settlement::SETTLEMENT_PROGRAM_ID;
use cow_solver_authority_client::instruction::{AddSolver, RemoveDelegate, RemoveSolver};
use cow_solver_authority_interface::data::delegate::fixtures::{ADD_ONLY, REMOVE_ONLY};
use solana_sdk::{
    instruction::{Instruction, InstructionError},
    signature::{Keypair, Signer},
};
use test_svm::util::{
    keys::{unique_keypair, unique_pubkey},
    transaction::{assert_instruction_error, send},
};

use crate::common::{
    delegate::add_delegate,
    settlement::{deploy_settlement, hand_over_solver_authority, is_solver},
    setup_init,
};

mod common;

#[test]
fn solver_authority_lifecycle() {
    let (svm, params) = setup_init();
    let (mut svm, settlement) = deploy_settlement(svm);
    let payer = &params.payer;

    // The settlement manager makes the program's state PDA the solver authority.
    hand_over_solver_authority(&mut svm, &settlement.manager, payer, &params.state_pda);

    // The program authority adds one delegate that can only add solvers and one
    // that can only remove them.
    let adder = unique_keypair();
    let remover = unique_keypair();
    add_delegate(&mut svm, &params, &adder.pubkey(), ADD_ONLY).expect("adding the adder");
    add_delegate(&mut svm, &params, &remover.pubkey(), REMOVE_ONLY).expect("adding the remover");

    // The adder adds a solver.
    let solver = unique_keypair();
    let add_solver = |delegate: &Keypair| AddSolver {
        program_id: params.program_id,
        settlement_program: SETTLEMENT_PROGRAM_ID,
        delegate: delegate.pubkey(),
        payer: payer.pubkey(),
        solver: solver.pubkey(),
    };
    send(&mut svm, payer, &[&adder], [add_solver(&adder)]).expect("adding the solver");
    assert!(is_solver(&svm, &settlement, &solver.pubkey()));

    // The solver can now settle on the settlement program.
    let settle = || -> [Instruction; 2] {
        [
            BeginSettle {
                program_id: SETTLEMENT_PROGRAM_ID,
                solver: solver.pubkey(),
                finalize_ix_index: 1,
                auction_id: 0,
                only_token_program: None,
                orders: &[],
            }
            .into(),
            FinalizeSettle {
                program_id: SETTLEMENT_PROGRAM_ID,
                begin_ix_index: 0,
                only_token_program: None,
                orders: &[],
            }
            .into(),
        ]
    };
    send(&mut svm, payer, &[&solver], settle()).expect("an empty settlement");

    // The remover removes the solver, which can no longer settle.
    let remove_solver = RemoveSolver {
        program_id: params.program_id,
        settlement_program: SETTLEMENT_PROGRAM_ID,
        delegate: remover.pubkey(),
        rent_recipient: payer.pubkey(),
        solver: solver.pubkey(),
    };
    send(&mut svm, payer, &[&remover], [remove_solver]).expect("removing the solver");
    assert!(!is_solver(&svm, &settlement, &solver.pubkey()));
    svm.expire_blockhash();
    assert_instruction_error(
        send(&mut svm, payer, &[&solver], settle()),
        SettlementError::UnauthorizedSolver,
    );

    // The program authority removes the adder, which can no longer add solvers.
    let remove_delegate = RemoveDelegate {
        program_id: params.program_id,
        authority: params.authority.pubkey(),
        rent_recipient: payer.pubkey(),
        delegate: adder.pubkey(),
    };
    send(&mut svm, payer, &[&params.authority], [remove_delegate]).expect("removing the adder");
    svm.expire_blockhash();
    assert_instruction_error(
        send(&mut svm, payer, &[&adder], [add_solver(&adder)]),
        // The closed delegate PDA is back to being owned by the system program.
        InstructionError::InvalidAccountOwner,
    );

    // The settlement manager can take the solver authority role back from the
    // program at any time, and hand it to a new account.
    let recovered_authority = unique_keypair();
    hand_over_solver_authority(
        &mut svm,
        &settlement.manager,
        payer,
        &recovered_authority.pubkey(),
    );
    let new_solver = unique_pubkey();
    let ix = SettlementAddSolver {
        program_id: SETTLEMENT_PROGRAM_ID,
        authority: recovered_authority.pubkey(),
        payer: payer.pubkey(),
        solver: new_solver,
    };
    send(&mut svm, payer, &[&recovered_authority], [ix]).expect("adding a solver directly");
    assert!(is_solver(&svm, &settlement, &new_solver));
}
