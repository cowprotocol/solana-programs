//! Shared types and instruction builders for the CoW Protocol solver authority program.

pub mod data;
pub mod instruction;
pub mod pda;

pub use instruction::{recover_discriminator, SolverAuthorityInstruction};
pub use pda::SolverAuthorityAccount;
