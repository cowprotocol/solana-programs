//! The `testing/cpi-caller` program, for tests that invoke a program through a
//! CPI.

use litesvm::LiteSVM;
use solana_sdk::pubkey::Pubkey;

use crate::util::keys::unique_pubkey;

pub const CPI_CALLER_SO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../target/deploy/test_cpi_caller.so"
);

/// Adds CPI caller test helper to the given SVM
pub fn setup(svm: &mut LiteSVM) -> Pubkey {
    let cpi_caller_id = unique_pubkey();
    svm.add_program_from_file(cpi_caller_id, CPI_CALLER_SO)
        .expect("test-cpi-caller .so not found, run `just build-test-programs` first");
    cpi_caller_id
}
