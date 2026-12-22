//! Helpers for tests that call into the settlement program.

use cow_settlement_client::instruction::{Initialize, TransferAuthority};
use cow_settlement_interface::{
    data::state::StateAccount, instruction::initialize::INITIALIZER, pda::state::find_state_pda,
    Role,
};
use cow_solver_authority::settlement::SETTLEMENT_PROGRAM_ID;
use cow_solver_authority_interface::data::delegate::Permissions;
use litesvm::LiteSVM;
use solana_sdk::{
    message::Message,
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    transaction::Transaction,
};
use test_svm::util::{keys::unique_keypair, transaction::send};

use super::{delegate::add_delegate, setup_init, InitializedParams};

/// The bytecode of the settlement program targeted by this contract (that of
/// `cow-settlement-interface`).
///
/// Releases of the interface should ship their program's verified builds under
/// `program_binary`, but the pinned one predates that.
/// For now the tests load the binary committed in `settlement/interface/`: the
/// verified build of `v0.5.4` for the deployment this crate targets, barn with
/// the `barn` feature and prod otherwise. Next time there's a new release of
/// the settlement program, don't use the hardcoded path but import the code
/// from the official interface!
#[cfg(not(feature = "barn"))]
pub const SETTLEMENT_SO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../settlement/interface/program-binary/cow_settlement-prod.so"
);
#[cfg(feature = "barn")]
pub const SETTLEMENT_SO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../settlement/interface/program-binary/cow_settlement-barn.so"
);

// A reminder to load the settlement binary from the interface instead of
// `SETTLEMENT_SO` once the workspace moves past release 0.5.4.
#[test]
fn settlement_interface_is_pinned_to_0_5_4() {
    assert!(
        include_str!("../../../../Cargo.toml").contains("cow-settlement-interface = \"=0.5.4\"")
    );
}

/// A settlement program deployed and initialized by [`deploy_settlement`].
pub struct SettlementParams {
    pub state_pda: Pubkey,
    pub manager: Keypair,
}

/// Deploy the compiled settlement program at the address the solver authority
/// program targets and initialize it, with a manager the test controls.
///
/// The settlement binary only works at the address baked into it, which is why
/// [`SETTLEMENT_SO`] follows the `barn` feature.
pub fn deploy_settlement(svm: LiteSVM) -> (LiteSVM, SettlementParams) {
    assert!(
        option_env!("SETTLEMENT_PROGRAM_ID").is_none(),
        "no settlement binary targets a custom `SETTLEMENT_PROGRAM_ID`: unset it to run this test",
    );
    let mut svm = svm;
    svm.add_program_from_file(SETTLEMENT_PROGRAM_ID, SETTLEMENT_SO)
        .expect("the settlement program fixture should load");

    let funds: u64 = 1_000_000_000;
    let missing = funds.saturating_sub(svm.get_balance(&INITIALIZER).unwrap_or_default());
    if missing > 0 {
        svm.airdrop(&INITIALIZER, missing)
            .expect("airdrop to the settlement initializer should succeed");
    }

    let manager = unique_keypair();
    let ix = Initialize {
        program_id: SETTLEMENT_PROGRAM_ID,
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
            state_pda: find_state_pda(&SETTLEMENT_PROGRAM_ID).0,
            manager,
        },
    )
}

/// `manager`, the settlement manager, hands the solver authority role to
/// `new_authority`, with `payer` paying the fees.
pub fn hand_over_solver_authority(
    svm: &mut LiteSVM,
    manager: &Keypair,
    payer: &Keypair,
    new_authority: &Pubkey,
) {
    let ix = TransferAuthority {
        program_id: SETTLEMENT_PROGRAM_ID,
        signer: manager.pubkey(),
        role: Role::SolverAuthority,
        new_authority: *new_authority,
    };
    send(svm, payer, &[manager], [ix]).expect("handover should succeed");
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

/// The program and the settlement program both initialized, with the program
/// holding the settlement program's solver authority role and a fresh
/// `delegate` added with `permissions`.
pub fn setup_with_delegate(
    permissions: Permissions,
) -> (LiteSVM, InitializedParams, SettlementParams, Keypair) {
    let (svm, params) = setup_init();
    let (mut svm, settlement) = deploy_settlement(svm);
    hand_over_solver_authority(
        &mut svm,
        &settlement.manager,
        &params.payer,
        &params.state_pda,
    );
    let delegate = unique_keypair();
    add_delegate(&mut svm, &params, &delegate.pubkey(), permissions)
        .expect("adding the delegate should succeed");
    (svm, params, settlement, delegate)
}
