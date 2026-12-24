//! Builder for the `Initialize` instruction.

use cow_solver_authority_interface::pda::state::find_state_pda;
use solana_instruction::Instruction;
use solana_pubkey::Pubkey;

/// Creates the state PDA, recording `authority` as the program's authority.
/// `payer` funds the state PDA's rent, signs, and must be the hardcoded
/// [`INITIALIZER`](cow_solver_authority_interface::instruction::initialize::INITIALIZER).
pub struct Initialize {
    pub program_id: Pubkey,
    pub payer: Pubkey,
    pub authority: Pubkey,
}

impl From<Initialize> for Instruction {
    fn from(builder: Initialize) -> Self {
        cow_solver_authority_interface::instruction::initialize::Initialize {
            program_id: builder.program_id,
            payer: builder.payer,
            state_pda: find_state_pda(&builder.program_id).0,
            authority: builder.authority,
        }
        .into()
    }
}
