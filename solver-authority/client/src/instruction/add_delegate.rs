//! Builder for the `AddDelegate` instruction.

use cow_solver_authority_interface::{
    data::delegate::Permissions,
    pda::{delegate::find_delegate_pda, state::find_state_pda},
};
use solana_instruction::Instruction;
use solana_pubkey::Pubkey;

/// Makes `delegate` a delegate with `permissions`. Signed by `authority`, which
/// must be the current authority; `payer` funds the delegate PDA's rent.
pub struct AddDelegate {
    pub program_id: Pubkey,
    pub authority: Pubkey,
    pub payer: Pubkey,
    pub delegate: Pubkey,
    pub permissions: Permissions,
}

impl From<AddDelegate> for Instruction {
    fn from(builder: AddDelegate) -> Self {
        cow_solver_authority_interface::instruction::add_delegate::AddDelegate {
            program_id: builder.program_id,
            authority: builder.authority,
            payer: builder.payer,
            state_pda: find_state_pda(&builder.program_id).0,
            delegate_pda: find_delegate_pda(&builder.program_id, &builder.delegate).0,
            delegate: builder.delegate,
            permissions: builder.permissions,
        }
        .into()
    }
}
