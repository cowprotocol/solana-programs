//! Compute-unit benchmarking labels for the settlement integration tests.

use litesvm::{types::TransactionResult, LiteSVM};
use solana_sdk::transaction::VersionedTransaction;
use std::fmt;
use test_utils::benchmark::Program;

/// [`test_utils::benchmark::send_transaction_metered`], recording into the
/// settlement report.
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
    test_utils::benchmark::send_transaction_metered(svm, tx, label, Program::Settlement)
}

/// The kind of transaction a metered test measures. Naming a measurement with a
/// variant rather than a free-form string keeps the same transaction spelled the
/// same way across tests, so `bench-report.json` stays comparable between runs.
#[derive(Debug, Clone, Copy)]
pub enum BenchLabel {
    Initialize,
    CreateOrder,
    CancelOrder,
    CreateSettlementOwnedOrder,
    CreateBuffers,
    ReclaimBuffer,
    ReclaimOrder,
    Settle,
    TransferAuthority,
    AddSolver,
    RemoveSolver,
    WithdrawNativeSol,
}

impl fmt::Display for BenchLabel {
    /// Spelled out rather than derived from [`Debug`], so the report keeps the
    /// word boundaries a lower-cased `CreateOrder` would lose.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Initialize => "initialize",
            Self::CreateOrder => "create_order",
            Self::CancelOrder => "cancel_order",
            Self::CreateSettlementOwnedOrder => "create_settlement_owned_order",
            Self::CreateBuffers => "create_buffers",
            Self::ReclaimBuffer => "reclaim_buffer",
            Self::ReclaimOrder => "reclaim_order",
            Self::Settle => "settle",
            Self::TransferAuthority => "transfer_authority",
            Self::AddSolver => "add_solver",
            Self::RemoveSolver => "remove_solver",
            Self::WithdrawNativeSol => "withdraw_native_sol",
        })
    }
}
