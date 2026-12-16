//! Assertions on transaction outcomes.

use solana_sdk::{instruction::InstructionError, transaction::TransactionError};

/// Assert that the transaction failed with `expected` on its first
/// instruction. Use [`assert_instruction_error_at`] when the failing
/// instruction isn't the first one.
#[track_caller]
pub fn assert_instruction_error<T>(
    result: Result<T, TransactionError>,
    expected: impl Into<InstructionError>,
) {
    assert_instruction_error_at(0, result, expected);
}

#[track_caller]
pub fn assert_instruction_error_at<T>(
    ix_idx: u8,
    result: Result<T, TransactionError>,
    expected: impl Into<InstructionError>,
) {
    assert_eq!(
        result.err(),
        Some(TransactionError::InstructionError(ix_idx, expected.into()))
    );
}
