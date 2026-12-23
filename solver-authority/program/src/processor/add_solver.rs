//! `AddSolver` instruction handler.

use cow_solver_authority_interface::{
    instruction::{add_solver::AddSolverInput, InstructionInputParsing},
    pda::state::STATE_PDA_SEEDS,
    SolverAuthorityError,
};
use pinocchio::{
    cpi::{invoke_signed, Seed, Signer},
    instruction::{InstructionAccount, InstructionView},
    AccountView, Address, ProgramResult,
};

use crate::processor::utils::auth::require_delegate;

pub fn process_add_solver(
    program_id: &Address,
    accounts: &mut [AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    let AddSolverInput {
        delegate,
        payer,
        settlement_state_pda,
        system_program,
        state_pda,
        delegate_pda,
        settlement_program,
        solver: _,
    } = AddSolverInput::parse(instruction_data, accounts)?;

    if !require_delegate(program_id, delegate, delegate_pda)?.can_add {
        return Err(SolverAuthorityError::DelegateCannotAddSolvers.into());
    }

    // The state PDA signs as the settlement program's solver authority. If
    // `state_pda` isn't the canonical state PDA, the runtime doesn't grant it
    // the signature and the call fails with `PrivilegeEscalation`.
    let (_, bump) = Address::find_program_address(&STATE_PDA_SEEDS, program_id);
    let [base_seed] = STATE_PDA_SEEDS;
    let bump = [bump];
    let signer_seeds = [Seed::from(base_seed), Seed::from(&bump)];

    // `AddSolver` from the settlement program. Any program is accepted, so the
    // same state PDA can be the solver authority of several settlement
    // programs. Its signature carries over into whatever the called program
    // calls in turn, though, so a delegate allowed to add solvers can do
    // anything the solver authority can, such as removing solvers, by passing a
    // program of its own.
    let instruction = InstructionView {
        program_id: settlement_program.address(),
        accounts: &[
            InstructionAccount::readonly_signer(state_pda.address()),
            InstructionAccount::writable_signer(payer.address()),
            InstructionAccount::writable(settlement_state_pda.address()),
            InstructionAccount::readonly(system_program.address()),
        ],
        // We reuse the instruction data instead of parsing and rebuilding for
        // CU efficiency.
        data: instruction_data,
    };
    invoke_signed(
        &instruction,
        &[state_pda, payer, settlement_state_pda, system_program],
        &[Signer::from(&signer_seeds)],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use cow_solver_authority_interface::instruction::add_solver::fixtures::{
        add_solver_data, NUM_ACCOUNTS,
    };
    use pinocchio::error::ProgramError;
    use test_fixtures::account_view::fake_sequential_accounts;
    use test_fixtures::key::pubkey_from_seed;

    #[test]
    fn process_add_solver_propagates_parse_error() {
        let mut data = add_solver_data();
        data.push(0); // trailing byte triggers a parse error
        let mut accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            process_add_solver(&pubkey_from_seed("program id"), &mut accounts, &data),
            Err(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn process_add_solver_requires_a_delegate() {
        let mut accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            process_add_solver(
                &pubkey_from_seed("program id"),
                &mut accounts,
                &add_solver_data()
            ),
            Err(ProgramError::MissingRequiredSignature),
        );
    }
}
