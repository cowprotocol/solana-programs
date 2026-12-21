//! Building and sending transactions, and assertions on their outcomes.

use litesvm::{types::TransactionMetadata, LiteSVM};
use solana_sdk::{
    instruction::{Instruction, InstructionError},
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    transaction::{Transaction, TransactionError},
};

/// Assemble `instructions` into a transaction with `payer` as fee payer,
/// signed by `payer` and `additional_signers`.
pub fn signed_tx(
    svm: &LiteSVM,
    payer: &Keypair,
    additional_signers: &[&Keypair],
    instructions: impl IntoIterator<Item: Into<Instruction>>,
) -> Transaction {
    let instructions: Vec<Instruction> = instructions.into_iter().map(Into::into).collect();
    let mut signers = vec![payer];
    signers.extend_from_slice(additional_signers);
    Transaction::new_signed_with_payer(
        &instructions,
        Some(&payer.pubkey()),
        &signers,
        svm.latest_blockhash(),
    )
}

/// Send the transaction built by [`signed_tx`], surfacing only the
/// transaction error on failure.
pub fn send(
    svm: &mut LiteSVM,
    payer: &Keypair,
    additional_signers: &[&Keypair],
    instructions: impl IntoIterator<Item: Into<Instruction>>,
) -> Result<TransactionMetadata, TransactionError> {
    let tx = signed_tx(svm, payer, additional_signers, instructions);
    svm.send_transaction(tx).map_err(|failed| failed.err)
}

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

/// Send `tx` and assert it's rejected because `pda` is not the canonical
/// address the program signs for. The runtime grants the PDA signature only
/// for the canonical address, so signing `CreateAccount` for any other `pda`
/// fails the CPI with `PrivilegeEscalation` and leaves `pda` uncreated.
#[track_caller]
pub fn assert_rejected_as_noncanonical_pda(svm: &mut LiteSVM, tx: Transaction, pda: &Pubkey) {
    assert_instruction_error(
        svm.send_transaction(tx).map_err(|meta| meta.err),
        InstructionError::PrivilegeEscalation,
    );
    assert!(
        svm.get_account(pda).is_none(),
        "rejected PDA must not have been created"
    );
}
