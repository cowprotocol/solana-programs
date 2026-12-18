//! Deterministic keys, so test runs are reproducible.

use solana_sdk::{pubkey::Pubkey, signature::Keypair};
use std::cell::Cell;

thread_local! {
    /// Counter behind [`unique_pubkey`] and [`unique_keypair`]. Needs to be
    /// thread local because parallel executed tests would share the same memory
    /// cell. The test harness runs each test on its own thread, so each test
    /// starts from zero.
    static NEXT_SEED: Cell<u64> = const { Cell::new(0) };
}

fn next_seed() -> [u8; 32] {
    let n = NEXT_SEED.with(|next| {
        let n = next.get();
        next.set(n.wrapping_add(1));
        n
    });
    // Changing the domain string changes every generated key, and with them PDA
    // bumps and compute-unit measurements.
    solana_sha256_hasher::hashv(&[b"settlement tests seed", &n.to_le_bytes()]).to_bytes()
}

/// A deterministic stand-in for `Pubkey::new_unique`, which is banned in these
/// tests (see `clippy.toml`).
pub fn unique_pubkey() -> Pubkey {
    Pubkey::new_from_array(next_seed())
}

/// A deterministic stand-in for `Keypair::new`, which is banned in these tests
/// (see `clippy.toml`). `Keypair::new` draws from the OS random source
pub fn unique_keypair() -> Keypair {
    Keypair::new_from_array(next_seed())
}
