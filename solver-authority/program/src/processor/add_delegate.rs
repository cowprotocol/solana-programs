//! `AddDelegate` instruction handler.

use cow_solver_authority_interface::{
    data::{
        delegate::{DelegateAccount, WIDTH_DELEGATE},
        state::StateAccount,
    },
    instruction::{add_delegate::AddDelegateInput, InstructionInputParsing},
    pda::delegate::delegate_pda_seeds,
};
use pinocchio::{AccountView, Address, ProgramResult};

use crate::processor::utils::{auth::require_recorded_signer, pda::CanonicalPda};

pub fn process_add_delegate(
    program_id: &Address,
    accounts: &mut [AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    let AddDelegateInput {
        authority,
        payer,
        state_pda,
        delegate_pda,
        delegate,
        permissions,
    } = AddDelegateInput::parse(instruction_data, accounts)?;

    require_recorded_signer::<StateAccount<&[u8]>>(program_id, authority, state_pda)?;

    CanonicalPda {
        program_id,
        payer,
        pda: delegate_pda,
        size: u64::try_from(WIDTH_DELEGATE).expect("a delegate account size fits in a u64"),
        seeds: delegate_pda_seeds(delegate.address().as_array()),
    }
    .create_new()?;

    // A copied `AccountView` handle writes through to the same runtime account.
    let mut delegate_pda = *delegate_pda;
    DelegateAccount {
        delegate: *delegate.address(),
        permissions,
    }
    .initialize(&mut delegate_pda.try_borrow_mut()?)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cow_solver_authority_interface::instruction::add_delegate::fixtures::{
        add_delegate_data, NUM_ACCOUNTS,
    };
    use pinocchio::error::ProgramError;
    use test_fixtures::account_view::fake_sequential_accounts;
    use test_fixtures::key::pubkey_from_seed;

    #[test]
    fn process_add_delegate_propagates_parse_error() {
        let mut data = add_delegate_data();
        data.push(0); // trailing byte triggers a parse error
        let mut accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            process_add_delegate(&pubkey_from_seed("program id"), &mut accounts, &data),
            Err(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn process_add_delegate_requires_the_authority() {
        // Sequential fake accounts don't sign.
        let mut accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            process_add_delegate(
                &pubkey_from_seed("program id"),
                &mut accounts,
                &add_delegate_data()
            ),
            Err(ProgramError::MissingRequiredSignature),
        );
    }
}
