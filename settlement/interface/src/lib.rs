//! Shared types and instruction builders for the CoW Protocol settlement program.

pub use solana_instruction::{AccountMeta, Instruction};
pub use solana_pubkey::Pubkey;

solana_pubkey::declare_id!("Moook87DzJ25dELx3LXJ3dnu5a4ERVFwKo1PWWF4p7Y");

/// Program address of the production settlement deployment.
pub const PROD_ID: Pubkey = ID;

/// Program address of the staging ("barn") settlement deployment.
pub const BARN_ID: Pubkey = Pubkey::from_str_const("EzHqcdJssenE2R8xogJ8wpL66PRQet9M6ubpsX4QxpPb");

pub mod data;
pub mod error;
pub mod instruction;
pub mod pda;
#[cfg(feature = "program-binary")]
pub mod program_binary;
pub mod role;
pub mod token_program;

pub use error::{parse_settlement_error, SettlementError};
pub use instruction::{recover_discriminator, SettlementInstruction};
pub use pda::SettlementAccount;
pub use role::Role;

/// Test fixtures for building settlement values. Exposed under the
/// `test-fixtures` feature (and unconditionally for this crate's own
/// `cargo test`) so other crates can reuse them.
#[cfg(any(test, feature = "test-fixtures"))]
pub mod fixtures {
    use core::num::NonZeroU64;

    /// Wrap a known-non-zero `u64` in a [`NonZeroU64`], as `amount.nz()`.
    /// Used to make test code shorter.
    pub trait IntoNonZero {
        fn nz(self) -> NonZeroU64;
    }

    impl IntoNonZero for u64 {
        #[track_caller]
        fn nz(self) -> NonZeroU64 {
            NonZeroU64::new(self).expect("value must be non-zero")
        }
    }
}
