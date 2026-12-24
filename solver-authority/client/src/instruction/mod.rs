//! Instruction builders for the solver authority program.
//!
//! A single place for client callers to reach for instruction constructors.
//! The instruction builders are the same as those in the interface, but they
//! provide a simplified interface at the price of more computation done
//! by the function, making it more suitable for off-chain use.

pub mod add_delegate;
pub mod add_solver;
pub mod initialize;
pub mod remove_delegate;
pub mod remove_solver;
pub mod transfer_authority;

pub use add_delegate::AddDelegate;
pub use add_solver::AddSolver;
pub use initialize::Initialize;
pub use remove_delegate::RemoveDelegate;
pub use remove_solver::RemoveSolver;
pub use transfer_authority::TransferAuthority;
