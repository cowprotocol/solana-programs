//! Shared scaffolding for the solver authority integration tests.

#![allow(
    dead_code,
    reason = "integration tests compile as separate crates, so items only used by a subset of the test binaries look dead to the others"
)]

pub mod benchmark;
pub mod delegate;

use cow_solver_authority_client::instruction::Initialize;
use cow_solver_authority_interface::{
    instruction::initialize::INITIALIZER, pda::state::find_state_pda,
};
use litesvm::LiteSVM;
use solana_sdk::{
    instruction::Instruction,
    message::Message,
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    transaction::Transaction,
};
use test_svm::util::keys::{unique_keypair, unique_pubkey};

pub const PROGRAM_SO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../target/deploy/cow_solver_authority.so"
);

/// Spin up a `LiteSVM`, deploy the compiled program at an arbitrary address,
/// and airdrop both a payer keypair and the initializer.
pub fn setup() -> (LiteSVM, Pubkey, Keypair) {
    let mut svm = LiteSVM::new();
    let program_id = unique_pubkey();
    svm.add_program_from_file(program_id, PROGRAM_SO)
        .expect("compiled program .so not found, run `just solver-authority::build` first");

    let payer = unique_keypair();
    svm.airdrop(&payer.pubkey(), 1_000_000_000)
        .expect("airdrop to payer should succeed");
    svm.airdrop(&INITIALIZER, 1_000_000_000)
        .expect("airdrop to initializer should succeed");

    (svm, program_id, payer)
}

/// Put `ix` in a transaction that [`INITIALIZER`] pays for and signs.
pub fn initializer_tx(svm: &LiteSVM, ix: impl Into<Instruction>) -> Transaction {
    let message =
        Message::new_with_blockhash(&[ix.into()], Some(&INITIALIZER), &svm.latest_blockhash());
    Transaction::new_unsigned(message)
}

/// Sign `ix` with `fee_payer` as the transaction fee payer and `signer` as the
/// keypair filling the instruction's signer slot.
pub fn signed_tx(
    svm: &LiteSVM,
    fee_payer: &Keypair,
    signer: &Keypair,
    ix: impl Into<Instruction>,
) -> Transaction {
    Transaction::new_signed_with_payer(
        &[ix.into()],
        Some(&fee_payer.pubkey()),
        &[fee_payer, signer],
        svm.latest_blockhash(),
    )
}

/// A program initialized by [`setup_init`], with the authority held as a
/// keypair the test can sign with.
pub struct InitializedParams {
    pub program_id: Pubkey,
    pub payer: Keypair,
    pub state_pda: Pubkey,
    pub authority: Keypair,
}

/// [`setup`] followed by a successful `Initialize` whose authority is a keypair
/// the test controls, so it can sign on its behalf.
pub fn setup_init() -> (LiteSVM, InitializedParams) {
    let (svm, program_id, payer) = setup();
    let authority = unique_keypair();

    // We don't have access to the initializer key.
    let mut svm = svm.with_sigverify(false);
    let tx = initializer_tx(
        &svm,
        Initialize {
            program_id,
            payer: INITIALIZER,
            authority: authority.pubkey(),
        },
    );
    svm.send_transaction(tx).expect("initialize should succeed");
    let svm = svm.with_sigverify(true);

    (
        svm,
        InitializedParams {
            program_id,
            payer,
            state_pda: find_state_pda(&program_id).0,
            authority,
        },
    )
}
