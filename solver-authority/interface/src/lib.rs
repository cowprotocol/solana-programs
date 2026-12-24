//! Shared types and instruction builders for the CoW Protocol solver authority program.

use solana_pubkey::Pubkey;

// Placeholder until the first deployment.
solana_pubkey::declare_id!("11111111111111111111111111111111");

/// Program address of the production solver authority deployment.
pub const PROD_ID: Pubkey = ID;

/// Program address of the staging ("barn") solver authority deployment.
// Placeholder until the first deployment.
pub const BARN_ID: Pubkey = Pubkey::from_str_const("11111111111111111111111111111111");

pub mod data;
pub mod error;
pub mod instruction;
pub mod pda;

pub use error::SolverAuthorityError;
pub use instruction::{recover_discriminator, SolverAuthorityInstruction};
pub use pda::SolverAuthorityAccount;
