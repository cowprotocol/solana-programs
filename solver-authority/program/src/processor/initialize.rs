//! `Initialize` instruction handler.

use cow_solver_authority_interface::{
    data::state::{StateAccount, StateInitArgs, WIDTH_STATE},
    instruction::{
        initialize::{InitializeInput, INITIALIZER},
        InstructionInputParsing,
    },
    pda::state::STATE_PDA_SEEDS,
};
use pinocchio::{error::ProgramError, AccountView, Address, ProgramResult};

use crate::processor::utils::pda::CanonicalPda;

pub fn process_initialize(
    program_id: &Address,
    accounts: &mut [AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    let InitializeInput {
        payer,
        state_pda,
        authority,
    } = InitializeInput::parse(instruction_data, accounts)?;

    if !payer.is_signer() || payer.address() != &INITIALIZER {
        return Err(ProgramError::MissingRequiredSignature);
    }

    CanonicalPda {
        program_id,
        payer,
        pda: state_pda,
        size: WIDTH_STATE as u64,
        seeds: STATE_PDA_SEEDS,
    }
    .create_new()?;

    let mut state_pda = *state_pda;
    StateAccount::initialize(state_pda.try_borrow_mut()?, &StateInitArgs { authority })?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cow_solver_authority_interface::instruction::initialize::fixtures::{
        initialize_data, NUM_ACCOUNTS,
    };
    use test_fixtures::account_view::{fake_account, fake_sequential_accounts, fake_signer};
    use test_fixtures::key::pubkey_from_seed;

    /// Arbitrary accounts behind a `payer` slot holding `payer`.
    fn accounts_paid_by(payer: AccountView) -> [AccountView; NUM_ACCOUNTS] {
        let mut accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        accounts[0] = payer;
        accounts
    }

    #[test]
    fn process_initialize_propagates_parse_error() {
        let mut data = initialize_data();
        data.push(0); // make the data too long to trigger a parse error
        let mut accounts = accounts_paid_by(fake_signer(INITIALIZER));
        assert_eq!(
            process_initialize(&pubkey_from_seed("program id"), &mut accounts, &data),
            Err(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn process_initialize_rejects_payer_other_than_initializer() {
        let mut accounts = accounts_paid_by(fake_signer(pubkey_from_seed("not the initializer")));
        assert_eq!(
            process_initialize(
                &pubkey_from_seed("program id"),
                &mut accounts,
                &initialize_data()
            ),
            Err(ProgramError::MissingRequiredSignature),
        );
    }

    #[test]
    fn process_initialize_rejects_nonsigner_initializer() {
        // `fake_account`, unlike `fake_signer`, leaves the signer flag clear.
        let mut accounts = accounts_paid_by(fake_account(INITIALIZER));
        assert_eq!(
            process_initialize(
                &pubkey_from_seed("program id"),
                &mut accounts,
                &initialize_data()
            ),
            Err(ProgramError::MissingRequiredSignature),
        );
    }
}
