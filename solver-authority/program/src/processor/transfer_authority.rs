//! `TransferAuthority` instruction handler.
//!
//! It transfers the authority recorded in the state PDA to another account in a
//! single step. The transfer must come from the current authority.

use cow_solver_authority_interface::{
    data::state::StateAccount,
    instruction::{transfer_authority::TransferAuthorityInput, InstructionInputParsing},
};
use pinocchio::{error::ProgramError, AccountView, Address, ProgramResult};

pub fn process_transfer_authority(
    program_id: &Address,
    accounts: &mut [AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    let TransferAuthorityInput {
        authority,
        state_pda,
        new_authority,
    } = TransferAuthorityInput::parse(instruction_data, accounts)?;

    if !authority.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }

    // The state PDA is checked by confirming it's owned by this program and
    // that it carries the state discriminator (checked by `attach`).
    if !state_pda.owned_by(program_id) {
        return Err(ProgramError::InvalidAccountOwner);
    }

    // A copied `AccountView` writes through to the same runtime account, so the
    // mutable view goes through this local copy.
    let mut state_pda = *state_pda;
    let mut state = StateAccount::attach(state_pda.try_borrow_mut()?)?;

    if authority.address() != &state.authority() {
        return Err(ProgramError::IncorrectAuthority);
    }

    state.set_authority(new_authority.address());

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cow_solver_authority_interface::instruction::transfer_authority::fixtures::{
        transfer_authority_data, NUM_ACCOUNTS,
    };
    use test_fixtures::account_view::{fake_account, fake_sequential_accounts, fake_signer};
    use test_fixtures::key::pubkey_from_seed;

    #[test]
    fn process_transfer_authority_propagates_parse_error() {
        let mut data = transfer_authority_data();
        data.push(0); // trailing byte triggers a parse error
        let mut accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            process_transfer_authority(&pubkey_from_seed("program id"), &mut accounts, &data),
            Err(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn process_transfer_authority_rejects_nonsigner_authority() {
        // `fake_account`, unlike `fake_signer`, leaves the signer flag clear.
        let mut accounts = [
            fake_account(pubkey_from_seed("authority")),
            fake_account(pubkey_from_seed("state pda")),
            fake_account(pubkey_from_seed("new authority")),
        ];
        assert_eq!(
            process_transfer_authority(
                &pubkey_from_seed("program id"),
                &mut accounts,
                &transfer_authority_data()
            ),
            Err(ProgramError::MissingRequiredSignature),
        );
    }

    #[test]
    fn process_transfer_authority_rejects_state_not_owned_by_the_program() {
        // Fake accounts are owned by the zero address, not the program.
        let mut accounts = [
            fake_signer(pubkey_from_seed("authority")),
            fake_account(pubkey_from_seed("state pda")),
            fake_account(pubkey_from_seed("new authority")),
        ];
        assert_eq!(
            process_transfer_authority(
                &pubkey_from_seed("program id"),
                &mut accounts,
                &transfer_authority_data()
            ),
            Err(ProgramError::InvalidAccountOwner),
        );
    }
}
