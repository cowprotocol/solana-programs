//! Off-chain decoded snapshot of a delegate account.

use cow_solver_authority_interface::data::delegate::{DelegateAccount, Permissions};
use solana_program_error::ProgramError;
use solana_pubkey::Pubkey;

/// An owned, decoded snapshot of a delegate account.
/// Similar to [`DelegateAccount`], but it fully owns its data.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DecodedDelegateAccount {
    pub delegate: Pubkey,
    pub permissions: Permissions,
}

impl TryFrom<&[u8]> for DecodedDelegateAccount {
    type Error = ProgramError;

    fn try_from(bytes: &[u8]) -> Result<Self, Self::Error> {
        let account = DelegateAccount::attach(bytes)?;
        Ok(Self {
            delegate: account.delegate(),
            permissions: account.permissions(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cow_solver_authority_interface::data::delegate::{
        fixtures::{arb_delegation, delegate_account_bytes},
        Delegation, WIDTH_DELEGATE,
    };
    use cow_solver_authority_interface::SolverAuthorityAccount;
    use proptest::prelude::*;
    use test_fixtures::key::pubkey_from_seed;

    /// A valid delegation, for tests where its content doesn't matter.
    fn sample_delegation() -> Delegation {
        Delegation {
            delegate: pubkey_from_seed("delegate"),
            permissions: Permissions {
                can_add: true,
                can_remove: false,
            },
        }
    }

    proptest! {
        #[test]
        fn decodes_the_delegate(args in arb_delegation()) {
            let bytes = delegate_account_bytes(&args);

            let decoded =
                DecodedDelegateAccount::try_from(&bytes[..]).expect("valid delegate account");
            prop_assert_eq!(
                decoded,
                DecodedDelegateAccount {
                    delegate: args.delegate,
                    permissions: args.permissions,
                }
            );
        }
    }

    #[test]
    fn rejects_too_short_account() {
        let bytes = delegate_account_bytes(&sample_delegation());
        assert!(DecodedDelegateAccount::try_from(&bytes[..WIDTH_DELEGATE - 1]).is_err());
    }

    #[test]
    fn rejects_too_long_account() {
        let mut bytes = delegate_account_bytes(&sample_delegation()).to_vec();
        bytes.push(0x00);
        assert!(DecodedDelegateAccount::try_from(&bytes[..]).is_err());
    }

    #[test]
    fn rejects_invalid_discriminator() {
        // A state account's discriminator in an otherwise valid delegate account.
        let mut bytes = delegate_account_bytes(&sample_delegation());
        bytes[0] = SolverAuthorityAccount::State.discriminator();
        assert!(DecodedDelegateAccount::try_from(&bytes[..]).is_err());
    }
}
