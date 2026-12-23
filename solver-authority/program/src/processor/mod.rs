//! Instruction dispatch for the solver authority program.

mod add_delegate;
mod add_solver;
mod initialize;
mod remove_delegate;
mod remove_solver;
mod transfer_authority;
mod utils;

use add_delegate::process_add_delegate;
use add_solver::process_add_solver;
use initialize::process_initialize;
use remove_delegate::process_remove_delegate;
use remove_solver::process_remove_solver;
use transfer_authority::process_transfer_authority;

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
        SolverAuthorityInstruction::TransferAuthority => {
            process_transfer_authority(program_id, accounts, instruction_data)
        }
        SolverAuthorityInstruction::AddDelegate => {
            process_add_delegate(program_id, accounts, instruction_data)
        }
        SolverAuthorityInstruction::RemoveDelegate => {
            process_remove_delegate(program_id, accounts, instruction_data)
        }
        SolverAuthorityInstruction::AddSolver => {
            process_add_solver(program_id, accounts, instruction_data)
        }
        SolverAuthorityInstruction::RemoveSolver => {
            process_remove_solver(program_id, accounts, instruction_data)
        }
    }
}
