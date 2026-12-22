//! Shared types and instruction builders for the CoW Protocol solver authority program.

pub mod data;
pub mod error;
pub mod instruction;
pub mod pda;

pub use error::SolverAuthorityError;
pub use instruction::{recover_discriminator, SolverAuthorityInstruction};
pub use pda::SolverAuthorityAccount;
