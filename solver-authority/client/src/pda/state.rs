//! Off-chain decoded snapshot of a state account.

use cow_solver_authority_interface::{data::state::StateAccount, Pubkey};
use solana_program_error::ProgramError;

/// An owned, decoded snapshot of a state account.
/// Similar to [`StateAccount`], but it fully owns its data.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DecodedStateAccount {
    pub authority: Pubkey,
}

impl TryFrom<&[u8]> for DecodedStateAccount {
    type Error = ProgramError;

    fn try_from(bytes: &[u8]) -> Result<Self, Self::Error> {
        let state = StateAccount::attach(bytes)?;
        Ok(Self {
            authority: state.authority(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cow_solver_authority_interface::data::state::{
        fixtures::state_account_bytes, StateInitArgs, WIDTH_STATE,
    };
    use cow_solver_authority_interface::fixtures::pubkey_from_seed;

    #[test]
    fn decodes_the_state() {
        let authority = pubkey_from_seed("authority");
        let bytes = state_account_bytes(&StateInitArgs { authority });

        let decoded = DecodedStateAccount::try_from(&bytes[..]).expect("valid state account");
        assert_eq!(decoded, DecodedStateAccount { authority });
    }

    #[test]
    fn rejects_too_short_account() {
        let bytes = state_account_bytes(&StateInitArgs {
            authority: pubkey_from_seed("authority"),
        });
        assert!(DecodedStateAccount::try_from(&bytes[..WIDTH_STATE - 1]).is_err());
    }
}
