//! The `testing/settlement-impostor` program, for tests that pass a program
//! impersonating a settlement program.

use litesvm::LiteSVM;
use solana_sdk::pubkey::Pubkey;

use crate::util::keys::unique_pubkey;

pub const SETTLEMENT_IMPOSTOR_SO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../target/deploy/test_settlement_impostor.so"
);

/// Deploy the settlement impostor program at a fresh address and return it.
pub fn setup(svm: &mut LiteSVM) -> Pubkey {
    let impostor_id = unique_pubkey();
    svm.add_program_from_file(impostor_id, SETTLEMENT_IMPOSTOR_SO)
        .expect("test-settlement-impostor .so not found, run `just build-test-programs` first");
    impostor_id
}
