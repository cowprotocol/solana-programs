//! `RemoveDelegate` instruction handler.

use cow_solver_authority_interface::{
    data::{delegate::DelegateAccount, state::StateAccount},
    instruction::{remove_delegate::RemoveDelegateInput, InstructionInputParsing},
};
use pinocchio::{error::ProgramError, AccountView, Address, ProgramResult};

use crate::processor::utils::auth::require_recorded_signer;

pub fn process_remove_delegate(
    program_id: &Address,
    accounts: &mut [AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    let RemoveDelegateInput {
        authority,
        rent_recipient,
        state_pda,
        delegate_pda,
        delegate,
    } = RemoveDelegateInput::parse(instruction_data, accounts)?;

    require_recorded_signer::<StateAccount<&[u8]>>(program_id, authority, state_pda)?;

    // A delegate PDA is identified by being owned by this program and carrying
    // the delegate discriminator: only `AddDelegate` creates it.
    if !delegate_pda.owned_by(program_id) {
        return Err(ProgramError::InvalidAccountOwner);
    }
    let delegate_account = DelegateAccount::try_from(&delegate_pda.try_borrow()?[..])?;
    if delegate_account.delegate != *delegate.address() {
        return Err(ProgramError::InvalidArgument);
    }

    // Copied `AccountView` handles write through to the same runtime accounts.
    let (mut delegate_pda, mut rent_recipient) = (*delegate_pda, *rent_recipient);
    rent_recipient.set_lamports(
        rent_recipient
            .lamports()
            .checked_add(delegate_pda.lamports())
            .ok_or(ProgramError::ArithmeticOverflow)?,
    );
    // Closing also zeroes the lamports.
    delegate_pda.close()?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cow_solver_authority_interface::instruction::remove_delegate::fixtures::{
        remove_delegate_data, NUM_ACCOUNTS,
    };
    use test_fixtures::account_view::fake_sequential_accounts;
    use test_fixtures::key::pubkey_from_seed;

    #[test]
    fn process_remove_delegate_propagates_parse_error() {
        let mut data = remove_delegate_data();
        data.push(0); // trailing byte triggers a parse error
        let mut accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            process_remove_delegate(&pubkey_from_seed("program id"), &mut accounts, &data),
            Err(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn process_remove_delegate_requires_the_authority() {
        // Sequential fake accounts don't sign.
        let mut accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            process_remove_delegate(
                &pubkey_from_seed("program id"),
                &mut accounts,
                &remove_delegate_data()
            ),
            Err(ProgramError::MissingRequiredSignature),
        );
    }
}
