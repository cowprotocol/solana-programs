//! Delegate PDA seeds and address derivation.
//!
//! Each delegate has its own PDA, keyed by the delegate's address, so there is
//! at most one per delegate. It records the delegate's permissions (see
//! [`crate::data::delegate`]).

use solana_pubkey::Pubkey;

use crate::pda::SOLVER_AUTHORITY_SEED;

/// Trailing seed identifying the delegate PDAs.
pub const DELEGATE_SEED: &[u8] = b"delegate";

/// Canonical seed components for the PDA of `delegate`.
pub const fn delegate_pda_seeds(delegate: &[u8; 32]) -> [&[u8]; 3] {
    [SOLVER_AUTHORITY_SEED, delegate, DELEGATE_SEED]
}

/// Derive the PDA address (and bump) of `delegate` under `program_id`.
pub fn find_delegate_pda(program_id: &Pubkey, delegate: &Pubkey) -> (Pubkey, u8) {
    Pubkey::find_program_address(&delegate_pda_seeds(delegate.as_array()), program_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_fixtures::key::pubkey_from_seed;

    #[test]
    fn delegate_pda_regression() {
        assert_eq!(
            find_delegate_pda(
                &pubkey_from_seed("program id"),
                &pubkey_from_seed("delegate")
            ),
            (
                solana_pubkey::pubkey!("4fsvzsRhmvFcrktXRWfYwCta1mvKabhAXVH8K3SXNTQA"),
                255
            ),
        );
    }
}
