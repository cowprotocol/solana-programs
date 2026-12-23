//! Helpers for tests that call into the settlement program.

use cow_settlement_client::instruction::{Initialize, TransferAuthority};
use cow_settlement_interface::{
    data::state::StateAccount, instruction::initialize::INITIALIZER, pda::state::find_state_pda,
    Role, BARN_ID, PROD_ID,
};
use cow_solver_authority_interface::{
    data::delegate::Permissions, instruction::add_solver::AddSolver as AddSolverRaw,
    pda::delegate::find_delegate_pda,
};
use litesvm::LiteSVM;
use solana_sdk::{
    message::Message,
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    transaction::Transaction,
};
use test_svm::util::{keys::unique_keypair, transaction::send};

use super::{delegate::add_delegate, setup_init, InitializedParams};

/// A deployment of the settlement program (that of `cow-settlement-interface`):
/// its address and its bytecode, which only works at that address.
///
/// Releases of the interface should ship their program's verified builds under
/// `program_binary`, but the pinned one predates that.
/// For now the tests load the binaries committed in `settlement/interface/`:
/// the verified builds of `v0.5.4`. Next time there's a new release of the
/// settlement program, don't use the hardcoded paths but import the code from
/// the official interface!
pub struct SettlementDeployment {
    pub program_id: Pubkey,
    pub binary: &'static str,
}

/// The production settlement program.
pub const PROD: SettlementDeployment = SettlementDeployment {
    program_id: PROD_ID,
    binary: concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../settlement/interface/program-binary/cow_settlement-prod.so"
    ),
};

/// The staging ("barn") settlement program.
pub const BARN: SettlementDeployment = SettlementDeployment {
    program_id: BARN_ID,
    binary: concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../settlement/interface/program-binary/cow_settlement-barn.so"
    ),
};

// A reminder to load the settlement binaries from the interface instead of
// [`PROD`] and [`BARN`] once the workspace moves past release 0.5.4.
#[test]
fn settlement_interface_is_pinned_to_0_5_4() {
    assert!(
        include_str!("../../../../Cargo.toml").contains("cow-settlement-interface = \"=0.5.4\"")
    );
}

/// A settlement program deployed and initialized by [`deploy_settlement`].
pub struct SettlementParams {
    pub program_id: Pubkey,
    pub state_pda: Pubkey,
    pub manager: Keypair,
}

/// Deploy `deployment` and initialize it, with a manager the test controls.
pub fn deploy_settlement(
    svm: LiteSVM,
    deployment: &SettlementDeployment,
) -> (LiteSVM, SettlementParams) {
    let mut svm = svm;
    svm.add_program_from_file(deployment.program_id, deployment.binary)
        .expect("the settlement program fixture should load");

    let funds: u64 = 1_000_000_000;
    let missing = funds.saturating_sub(svm.get_balance(&INITIALIZER).unwrap_or_default());
    if missing > 0 {
        svm.airdrop(&INITIALIZER, missing)
            .expect("airdrop to the settlement initializer should succeed");
    }

    let manager = unique_keypair();
    let ix = Initialize {
        program_id: deployment.program_id,
        payer: INITIALIZER,
        manager: manager.pubkey(),
        solver_authority: unique_keypair().pubkey(),
        reclaim_authority: unique_keypair().pubkey(),
        settlement_owned_order_authority: unique_keypair().pubkey(),
    };
    // We don't have access to the initializer key.
    let mut svm = svm.with_sigverify(false);
    let message =
        Message::new_with_blockhash(&[ix.into()], Some(&INITIALIZER), &svm.latest_blockhash());
    svm.send_transaction(Transaction::new_unsigned(message))
        .expect("settlement initialize should succeed");
    let svm = svm.with_sigverify(true);

    (
        svm,
        SettlementParams {
            program_id: deployment.program_id,
            state_pda: find_state_pda(&deployment.program_id).0,
            manager,
        },
    )
}

/// The manager of `settlement` hands its solver authority role to
/// `new_authority`, with `payer` paying the fees.
pub fn hand_over_solver_authority(
    svm: &mut LiteSVM,
    settlement: &SettlementParams,
    payer: &Keypair,
    new_authority: &Pubkey,
) {
    let ix = TransferAuthority {
        program_id: settlement.program_id,
        signer: settlement.manager.pubkey(),
        role: Role::SolverAuthority,
        new_authority: *new_authority,
    };
    send(svm, payer, &[&settlement.manager], [ix]).expect("handover should succeed");
}

/// Whether `solver` is in the settlement program's solver list.
pub fn is_solver(svm: &LiteSVM, settlement: &SettlementParams, solver: &Pubkey) -> bool {
    let data = svm
        .get_account(&settlement.state_pda)
        .expect("settlement state PDA should exist")
        .data;
    StateAccount::attach(&data[..])
        .expect("settlement state PDA should be a valid state account")
        .is_solver(solver)
}

/// The program and the production settlement program both initialized, with
/// the program holding the settlement program's solver authority role and a
/// fresh `delegate` added with `permissions`.
pub fn setup_with_delegate(
    permissions: Permissions,
) -> (LiteSVM, InitializedParams, SettlementParams, Keypair) {
    let (svm, params) = setup_init();
    let (mut svm, settlement) = deploy_settlement(svm, &PROD);
    hand_over_solver_authority(&mut svm, &settlement, &params.payer, &params.state_pda);
    let delegate = unique_keypair();
    add_delegate(&mut svm, &params, &delegate.pubkey(), permissions)
        .expect("adding the delegate should succeed");
    (svm, params, settlement, delegate)
}

/// A valid addition of `solver` by `delegate`, with the test payer funding it.
/// Tests change single fields to make it invalid.
pub fn addition(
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
        settlement_program: settlement.program_id,
        solver: *solver,
    }
}
