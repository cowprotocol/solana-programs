//! Builder for the `TransferAuthority` instruction.

use cow_solver_authority_interface::pda::state::find_state_pda;
use solana_instruction::Instruction;
use solana_pubkey::Pubkey;

/// Transfers the authority to `new_authority` in a single step. Signed by
/// `authority`, which must be the current authority.
pub struct TransferAuthority {
    pub program_id: Pubkey,
    pub authority: Pubkey,
    pub new_authority: Pubkey,
}

impl From<TransferAuthority> for Instruction {
    fn from(builder: TransferAuthority) -> Self {
        cow_solver_authority_interface::instruction::transfer_authority::TransferAuthority {
            program_id: builder.program_id,
            authority: builder.authority,
            state_pda: find_state_pda(&builder.program_id).0,
            new_authority: builder.new_authority,
        }
        .into()
    }
}
