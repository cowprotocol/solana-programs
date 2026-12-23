//! Authority checks shared across instruction handlers.

use cow_solver_authority_interface::data::{
    delegate::{DelegateAccount, Permissions},
    state::StateAccount,
};
use pinocchio::{error::ProgramError, AccountView, Address};

/// An account of this program that records which address may sign for it.
pub trait SignerRecord {
    /// What the account records besides the signer.
    type Output;

    /// Decode the account, returning the address that may sign for it and
    /// [`Self::Output`]. Fails if `bytes` aren't a valid account of this kind,
    /// including its discriminator.
    fn decode(bytes: &[u8]) -> Result<(Address, Self::Output), ProgramError>;
}

/// The authority recorded in the state PDA.
impl SignerRecord for StateAccount<&[u8]> {
    type Output = ();

    fn decode(bytes: &[u8]) -> Result<(Address, ()), ProgramError> {
        Ok((StateAccount::attach(bytes)?.authority(), ()))
    }
}

/// The delegate recorded in its delegate PDA, with its permissions.
impl SignerRecord for DelegateAccount {
    type Output = Permissions;

    fn decode(bytes: &[u8]) -> Result<(Address, Permissions), ProgramError> {
        let DelegateAccount {
            delegate,
            permissions,
        } = DelegateAccount::try_from(bytes)?;
        Ok((delegate, permissions))
    }
}

/// Confirm that `signer` signed and is the address recorded in `pda`, an
/// account of kind `T`, and return what else `pda` records.
#[must_use = "ignoring the result skips the signer check"]
pub fn require_recorded_signer<T: SignerRecord>(
    program_id: &Address,
    signer: &AccountView,
    pda: &AccountView,
) -> Result<T::Output, ProgramError> {
    if !signer.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    // `pda` is identified by being owned by this program and carrying the
    // discriminator of `T` (checked when decoding it): only this program's
    // handlers write it.
    if !pda.owned_by(program_id) {
        return Err(ProgramError::InvalidAccountOwner);
    }
    let (recorded_signer, output) = T::decode(&pda.try_borrow()?)?;
    if signer.address() != &recorded_signer {
        return Err(ProgramError::IncorrectAuthority);
    }

    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cow_solver_authority_interface::data::{
        delegate::{
            fixtures::{delegate_account_bytes, ALL_PERMISSIONS, REMOVE_ONLY},
            DelegateAccount, Permissions,
        },
        state::{fixtures::state_account_bytes, StateInitArgs},
    };
    use test_fixtures::account_view::{fake_account, fake_account_owned_by, fake_signer};
    use test_fixtures::key::pubkey_from_seed;

    /// A state PDA owned by `program_id` that records `authority`.
    fn state_pda_recording(program_id: Address, authority: Address) -> AccountView {
        fake_account_owned_by(
            pubkey_from_seed("state_pda_recording's state pda"),
            program_id,
            &state_account_bytes(&StateInitArgs { authority }),
        )
    }

    #[test]
    fn accepts_the_recorded_authority_as_signer() {
        let program_id = pubkey_from_seed("program id");
        let authority = pubkey_from_seed("authority");
        assert_eq!(
            require_recorded_signer::<StateAccount<&[u8]>>(
                &program_id,
                &fake_signer(authority),
                &state_pda_recording(program_id, authority),
            ),
            Ok(()),
        );
    }

    #[test]
    fn rejects_the_recorded_authority_if_it_did_not_sign() {
        let program_id = pubkey_from_seed("program id");
        let authority = pubkey_from_seed("authority");
        assert_eq!(
            require_recorded_signer::<StateAccount<&[u8]>>(
                &program_id,
                &fake_account(authority),
                &state_pda_recording(program_id, authority),
            ),
            Err(ProgramError::MissingRequiredSignature),
        );
    }

    #[test]
    fn rejects_a_signer_other_than_the_recorded_authority() {
        let program_id = pubkey_from_seed("program id");
        assert_eq!(
            require_recorded_signer::<StateAccount<&[u8]>>(
                &program_id,
                &fake_signer(pubkey_from_seed("impostor")),
                &state_pda_recording(program_id, pubkey_from_seed("authority")),
            ),
            Err(ProgramError::IncorrectAuthority),
        );
    }

    #[test]
    fn rejects_a_state_not_owned_by_the_program() {
        let authority = pubkey_from_seed("authority");
        let forged_state = state_pda_recording(pubkey_from_seed("other program"), authority);
        assert_eq!(
            require_recorded_signer::<StateAccount<&[u8]>>(
                &pubkey_from_seed("program id"),
                &fake_signer(authority),
                &forged_state,
            ),
            Err(ProgramError::InvalidAccountOwner),
        );
    }

    #[test]
    fn rejects_a_program_account_that_isnt_the_state() {
        let program_id = pubkey_from_seed("program id");
        let authority = pubkey_from_seed("authority");
        // A delegate account is owned by the program too, but carries the
        // delegate discriminator.
        let delegate_pda = fake_account_owned_by(
            pubkey_from_seed("delegate pda"),
            program_id,
            &delegate_account_bytes(&DelegateAccount {
                delegate: authority,
                permissions: ALL_PERMISSIONS,
            }),
        );
        assert_eq!(
            require_recorded_signer::<StateAccount<&[u8]>>(
                &program_id,
                &fake_signer(authority),
                &delegate_pda
            ),
            Err(ProgramError::InvalidAccountData),
        );
    }

    /// A delegate PDA owned by `program_id` that records `delegate` with
    /// `permissions`.
    fn delegate_pda_recording(
        program_id: Address,
        delegate: Address,
        permissions: Permissions,
    ) -> AccountView {
        fake_account_owned_by(
            pubkey_from_seed("delegate_pda_recording's delegate pda"),
            program_id,
            &delegate_account_bytes(&DelegateAccount {
                delegate,
                permissions,
            }),
        )
    }

    #[test]
    fn returns_the_permissions_of_the_recorded_delegate_as_signer() {
        let program_id = pubkey_from_seed("program id");
        let delegate = pubkey_from_seed("delegate");
        assert_eq!(
            require_recorded_signer::<DelegateAccount>(
                &program_id,
                &fake_signer(delegate),
                &delegate_pda_recording(program_id, delegate, REMOVE_ONLY),
            ),
            Ok(REMOVE_ONLY),
        );
    }

    #[test]
    fn rejects_the_recorded_delegate_if_it_did_not_sign() {
        let program_id = pubkey_from_seed("program id");
        let delegate = pubkey_from_seed("delegate");
        assert_eq!(
            require_recorded_signer::<DelegateAccount>(
                &program_id,
                &fake_account(delegate),
                &delegate_pda_recording(program_id, delegate, REMOVE_ONLY),
            ),
            Err(ProgramError::MissingRequiredSignature),
        );
    }

    #[test]
    fn rejects_a_signer_other_than_the_recorded_delegate() {
        let program_id = pubkey_from_seed("program id");
        assert_eq!(
            require_recorded_signer::<DelegateAccount>(
                &program_id,
                &fake_signer(pubkey_from_seed("impostor")),
                &delegate_pda_recording(program_id, pubkey_from_seed("delegate"), REMOVE_ONLY),
            ),
            Err(ProgramError::IncorrectAuthority),
        );
    }

    #[test]
    fn rejects_a_delegate_account_not_owned_by_the_program() {
        let delegate = pubkey_from_seed("delegate");
        let forged_delegate_pda =
            delegate_pda_recording(pubkey_from_seed("other program"), delegate, REMOVE_ONLY);
        assert_eq!(
            require_recorded_signer::<DelegateAccount>(
                &pubkey_from_seed("program id"),
                &fake_signer(delegate),
                &forged_delegate_pda,
            ),
            Err(ProgramError::InvalidAccountOwner),
        );
    }

    #[test]
    fn rejects_a_program_account_that_isnt_a_delegate() {
        let program_id = pubkey_from_seed("program id");
        let delegate = pubkey_from_seed("delegate");
        assert_eq!(
            require_recorded_signer::<DelegateAccount>(
                &program_id,
                &fake_signer(delegate),
                // The state account is owned by the program too, but carries
                // the state discriminator.
                &state_pda_recording(program_id, delegate),
            ),
            Err(ProgramError::InvalidAccountData),
        );
    }
}
