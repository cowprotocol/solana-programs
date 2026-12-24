//! Instruction dispatch for the solver authority program.

mod initialize;
mod utils;

use initialize::process_initialize;

use cow_solver_authority_interface::{recover_discriminator, SolverAuthorityInstruction};
use pinocchio::{AccountView, Address, ProgramResult};

pub fn process_instruction(
    program_id: &Address,
    accounts: &mut [AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    let (discriminator, _) = recover_discriminator(instruction_data)?;
    match discriminator {
        SolverAuthorityInstruction::Initialize => {
            process_initialize(program_id, accounts, instruction_data)
        }
    }
}
