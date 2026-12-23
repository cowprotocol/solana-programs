//! `RemoveSolver` instruction handler.

use cow_solver_authority_interface::{
    instruction::{remove_solver::RemoveSolverInput, InstructionInputParsing},
    SolverAuthorityError,
};
use pinocchio::{instruction::InstructionAccount, AccountView, Address, ProgramResult};

use crate::processor::utils::{auth::require_delegate, settlement::invoke_as_solver_authority};

pub fn process_remove_solver(
    program_id: &Address,
    accounts: &mut [AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    let RemoveSolverInput {
        delegate,
        rent_recipient,
        settlement_state_pda,
        state_pda,
        delegate_pda,
        settlement_program,
        solver: _,
    } = RemoveSolverInput::parse(instruction_data, accounts)?;

    if !require_delegate(program_id, delegate, delegate_pda)?.can_remove {
        return Err(SolverAuthorityError::DelegateCannotRemoveSolvers.into());
    }

    // `RemoveSolver` from the settlement program. We reuse the instruction
    // data instead of parsing and rebuilding for CU efficiency.
    invoke_as_solver_authority(
        program_id,
        settlement_program,
        &[
            InstructionAccount::readonly_signer(state_pda.address()),
            InstructionAccount::writable(rent_recipient.address()),
            InstructionAccount::writable(settlement_state_pda.address()),
        ],
        &[state_pda, rent_recipient, settlement_state_pda],
        instruction_data,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use cow_solver_authority_interface::instruction::remove_solver::fixtures::{
        remove_solver_data, NUM_ACCOUNTS,
    };
    use pinocchio::error::ProgramError;
    use test_fixtures::account_view::fake_sequential_accounts;
    use test_fixtures::key::pubkey_from_seed;

    #[test]
    fn process_remove_solver_propagates_parse_error() {
        let mut data = remove_solver_data();
        data.push(0); // trailing byte triggers a parse error
        let mut accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            process_remove_solver(&pubkey_from_seed("program id"), &mut accounts, &data),
            Err(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn process_remove_solver_requires_a_delegate() {
        let mut accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            process_remove_solver(
                &pubkey_from_seed("program id"),
                &mut accounts,
                &remove_solver_data()
            ),
            Err(ProgramError::MissingRequiredSignature),
        );
    }
}
