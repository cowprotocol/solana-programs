//! Compute-unit benchmarking labels for the solver authority integration tests.

use litesvm::{types::TransactionResult, LiteSVM};
use solana_sdk::transaction::VersionedTransaction;
use std::fmt;
use test_svm::benchmark::Program;

/// [`test_svm::benchmark::send_transaction_metered`], recording into the
/// solver authority report.
#[allow(
    clippy::result_large_err,
    reason = "mirrors litesvm::LiteSVM::send_transaction's own return type, which we don't control"
)]
#[track_caller]
pub fn send_transaction_metered(
    svm: &mut LiteSVM,
    tx: impl Into<VersionedTransaction>,
    label: BenchLabel,
) -> TransactionResult {
    test_svm::benchmark::send_transaction_metered(svm, tx, label, Program::SolverAuthority)
}

/// The kind of transaction a metered test measures.
#[derive(Debug, Clone, Copy)]
pub enum BenchLabel {
    Initialize,
    TransferAuthority,
    AddDelegate,
    RemoveDelegate,
    AddSolver,
    RemoveSolver,
}

impl fmt::Display for BenchLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Initialize => "initialize",
            Self::TransferAuthority => "transfer_authority",
            Self::AddDelegate => "add_delegate",
            Self::RemoveDelegate => "remove_delegate",
            Self::AddSolver => "add_solver",
            Self::RemoveSolver => "remove_solver",
        })
    }
}
