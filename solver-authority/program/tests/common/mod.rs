//! Shared scaffolding for the solver authority integration tests.

#![allow(
    dead_code,
    reason = "integration tests compile as separate crates, so items only used by a subset of the test binaries look dead to the others"
)]

pub mod benchmark;

use cow_solver_authority_interface::instruction::initialize::INITIALIZER;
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

/// Sign `ix` with `payer` as the transaction fee payer and only signer.
pub fn signed_tx(svm: &LiteSVM, payer: &Keypair, ix: impl Into<Instruction>) -> Transaction {
    Transaction::new_signed_with_payer(
        &[ix.into()],
        Some(&payer.pubkey()),
        &[payer],
        svm.latest_blockhash(),
    )
}
