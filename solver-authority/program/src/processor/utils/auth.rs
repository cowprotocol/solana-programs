//! Authority checks shared across instruction handlers.

use cow_solver_authority_interface::data::state::StateAccount;
use pinocchio::{error::ProgramError, AccountView, Address, ProgramResult};

/// Confirm that `authority` signed and is the authority recorded in
/// `state_pda`, and that `state_pda` is the state PDA.
#[must_use = "ignoring the result skips the authority check"]
pub fn require_authority(
    program_id: &Address,
    authority: &AccountView,
    state_pda: &AccountView,
) -> ProgramResult {
    if !authority.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    // The state PDA is checked by confirming it's owned by this program and
    // that it carries the state discriminator (checked by `attach`).
    if !state_pda.owned_by(program_id) {
        return Err(ProgramError::InvalidAccountOwner);
    }

    let state = StateAccount::attach(state_pda.try_borrow()?)?;
    if authority.address() != &state.authority() {
        return Err(ProgramError::IncorrectAuthority);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cow_solver_authority_interface::data::{
        delegate::{fixtures::delegate_account_bytes, DelegateAccount, Permissions},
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
            require_authority(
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
            require_authority(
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
            require_authority(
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
            require_authority(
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
                permissions: Permissions {
                    can_add: true,
                    can_remove: true,
                },
            }),
        );
        assert_eq!(
            require_authority(&program_id, &fake_signer(authority), &delegate_pda),
            Err(ProgramError::InvalidAccountData),
        );
    }
}
