//! Builder for the `RemoveDelegate` instruction.

use cow_solver_authority_interface::pda::{delegate::find_delegate_pda, state::find_state_pda};
use solana_instruction::Instruction;
use solana_pubkey::Pubkey;

/// Removes `delegate`, sending its PDA's rent to `rent_recipient`. Signed by
/// `authority`, which must be the current authority.
pub struct RemoveDelegate {
    pub program_id: Pubkey,
    pub authority: Pubkey,
    pub rent_recipient: Pubkey,
    pub delegate: Pubkey,
}

impl From<RemoveDelegate> for Instruction {
    fn from(builder: RemoveDelegate) -> Self {
        cow_solver_authority_interface::instruction::remove_delegate::RemoveDelegate {
            program_id: builder.program_id,
            authority: builder.authority,
            rent_recipient: builder.rent_recipient,
            state_pda: find_state_pda(&builder.program_id).0,
            delegate_pda: find_delegate_pda(&builder.program_id, &builder.delegate).0,
            delegate: builder.delegate,
        }
        .into()
    }
}
