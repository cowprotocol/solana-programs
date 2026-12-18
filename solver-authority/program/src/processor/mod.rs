//! Instruction dispatch for the solver authority program.

use pinocchio::{error::ProgramError, AccountView, Address, ProgramResult};

pub fn process_instruction(
    _program_id: &Address,
    _accounts: &mut [AccountView],
    _instruction_data: &[u8],
) -> ProgramResult {
    Err(ProgramError::InvalidInstructionData)
}
