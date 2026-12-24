//! Shared types and instruction builders for the CoW Protocol solver authority program.

use solana_pubkey::Pubkey;

solana_pubkey::declare_id!("ASooLGopske55bEQAZthFh1egYBm22oJpRSkpf7mrSvs");

/// Program address of the production solver authority deployment.
pub const PROD_ID: Pubkey = ID;

/// Program address of the staging ("barn") solver authority deployment.
pub const BARN_ID: Pubkey = Pubkey::from_str_const("BASedB2FB8EVbXeggrN49mrFdm78AaNDdSvQukmuQ7Ax");

pub mod data;
pub mod error;
pub mod instruction;
pub mod pda;
#[cfg(feature = "program-binary")]
pub mod program_binary;

pub use error::SolverAuthorityError;
pub use instruction::{recover_discriminator, SolverAuthorityInstruction};
pub use pda::SolverAuthorityAccount;
