//! Program-derived addresses under the solver authority program.
//!
//! Every PDA shares the [`SOLVER_AUTHORITY_SEED`] prefix; each submodule
//! defines the additional seeds and the derivation helper for one kind of PDA.

pub mod delegate;
pub mod state;

/// The seed used as a base for all account storage.
pub const SOLVER_AUTHORITY_SEED: &[u8] = b"solver authority";

/// Identifies the account type a given account's data belongs to, via the
/// single discriminator byte stored at its front. Starts at 128 to keep
/// account discriminators visually distinct from instruction discriminators.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum SolverAuthorityAccount {
    State = 128,
    Delegate = 129,
}

impl SolverAuthorityAccount {
    pub const fn discriminator(self) -> u8 {
        self as u8
    }
}
