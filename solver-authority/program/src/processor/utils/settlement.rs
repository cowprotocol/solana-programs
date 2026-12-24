//! Calls into the settlement program as its solver authority.

use cow_solver_authority_interface::pda::state::STATE_PDA_SEEDS;
use pinocchio::{
    cpi::{invoke_signed, Seed, Signer},
    error::ProgramError,
    instruction::{InstructionAccount, InstructionView},
    AccountView, Address, ProgramResult,
};

use crate::settlement::SETTLEMENT_PROGRAM_ID;

/// Call the settlement program with `data` and `accounts`, signed by the state
/// PDA as the settlement program's solver authority. `account_views` are the
/// views of `accounts`, in the same order. Fails with `IncorrectProgramId`
/// unless `settlement_program` is the settlement program this build targets.
pub fn invoke_as_solver_authority<const ACCOUNTS: usize>(
    program_id: &Address,
    settlement_program: &AccountView,
    accounts: &[InstructionAccount; ACCOUNTS],
    account_views: &[&AccountView; ACCOUNTS],
    data: &[u8],
) -> ProgramResult {
    if settlement_program.address() != &SETTLEMENT_PROGRAM_ID {
        return Err(ProgramError::IncorrectProgramId);
    }

    // If the state PDA among `accounts` isn't the canonical one, the runtime
    // doesn't grant it the signature and the call fails with
    // `PrivilegeEscalation`.
    let (_, bump) = Address::find_program_address(&STATE_PDA_SEEDS, program_id);
    let [base_seed] = STATE_PDA_SEEDS;
    let bump = [bump];
    let signer_seeds = [Seed::from(base_seed), Seed::from(&bump)];

    let instruction = InstructionView {
        program_id: &SETTLEMENT_PROGRAM_ID,
        accounts,
        data,
    };
    invoke_signed(&instruction, account_views, &[Signer::from(&signer_seeds)])
}
