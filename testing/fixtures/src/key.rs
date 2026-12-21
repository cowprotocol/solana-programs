//! Deterministic addresses, so tests are reproducible.

use solana_pubkey::Pubkey;

/// Deterministically generate a [`Pubkey`] by hashing a seed string, for
/// building fixtures with stable, readable addresses.
pub fn pubkey_from_seed(seed: &str) -> Pubkey {
    Pubkey::new_from_array(solana_sha256_hasher::hash(seed.as_bytes()).to_bytes())
}
