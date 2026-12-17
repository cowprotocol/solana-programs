//! Shared types and instruction builders for the CoW Protocol solver authority program.

pub use solana_pubkey::Pubkey;

pub mod data;
pub mod pda;

pub use pda::SolverAuthorityAccount;

/// Test fixtures for building values with stable, readable addresses. Exposed
/// under the `test-fixtures` feature (and unconditionally for this crate's own
/// `cargo test`) so other crates can reuse them.
#[cfg(any(test, feature = "test-fixtures"))]
pub mod fixtures {
    use crate::Pubkey;

    /// Deterministically generate a [`Pubkey`] by hashing a seed string, for
    /// building fixtures with stable, readable addresses.
    pub fn pubkey_from_seed(seed: &str) -> Pubkey {
        Pubkey::new_from_array(solana_sha256_hasher::hash(seed.as_bytes()).to_bytes())
    }
}
