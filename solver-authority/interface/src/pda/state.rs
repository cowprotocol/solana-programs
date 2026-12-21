//! State PDA seed and address derivation.
//!
//! There is a single state PDA per solver authority program, derived from
//! [`SOLVER_AUTHORITY_SEED`] alone. It records the authority (see
//! [`crate::data::state`]) and is the account that holds the settlement
//! program's solver authority role.

use solana_pubkey::Pubkey;

use crate::pda::SOLVER_AUTHORITY_SEED;

/// Canonical seed components for the state PDA.
pub const STATE_PDA_SEEDS: [&[u8]; 1] = [SOLVER_AUTHORITY_SEED];

/// Derive the state PDA address (and bump) under `program_id`.
pub fn find_state_pda(program_id: &Pubkey) -> (Pubkey, u8) {
    Pubkey::find_program_address(&STATE_PDA_SEEDS, program_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_fixtures::key::pubkey_from_seed;

    #[test]
    fn state_pda_regression() {
        assert_eq!(
            find_state_pda(&pubkey_from_seed("program id")),
            (
                solana_pubkey::pubkey!("4vdH2zXXUhaVsA3im6yiBVjjyi788Cqc3mMKd99z2KZ9"),
                253
            ),
        );
    }
}
