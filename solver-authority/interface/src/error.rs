//! Program-side errors surfaced by the solver authority program.

/// Program-side errors surfaced by the solver authority program.
/// The discriminant value is the on-chain `ProgramError::Custom` code.
///
/// Codes start at 1000 to stay apart from the settlement program's: its errors
/// propagate through `AddSolver`'s and `RemoveSolver`'s calls into it, and are
/// reported as this program's.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum SolverAuthorityError {
    /// `AddSolver`'s delegate doesn't have the permission to add solvers.
    DelegateCannotAddSolvers = 1000,
    /// `RemoveSolver`'s delegate doesn't have the permission to remove solvers.
    DelegateCannotRemoveSolvers = 1001,
}

impl From<SolverAuthorityError> for u32 {
    fn from(e: SolverAuthorityError) -> Self {
        e as u32
    }
}

impl From<SolverAuthorityError> for solana_program_error::ProgramError {
    fn from(e: SolverAuthorityError) -> Self {
        Self::Custom(e.into())
    }
}

impl From<SolverAuthorityError> for solana_instruction_error::InstructionError {
    fn from(e: SolverAuthorityError) -> Self {
        Self::Custom(e.into())
    }
}
