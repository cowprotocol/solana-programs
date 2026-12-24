//! Builder for the `RemoveSolver` instruction.

use cow_settlement_interface::pda::state::find_state_pda as find_settlement_state_pda;
use cow_solver_authority_interface::pda::{delegate::find_delegate_pda, state::find_state_pda};
use solana_instruction::Instruction;
use solana_pubkey::Pubkey;

/// Removes `solver` from the solver list of `settlement_program`, which must be
/// the settlement program the solver authority program was built for, sending
/// the freed rent to `rent_recipient`. Signed by `delegate`, which must be a
/// delegate allowed to remove solvers.
pub struct RemoveSolver {
    pub program_id: Pubkey,
    pub settlement_program: Pubkey,
    pub delegate: Pubkey,
    pub rent_recipient: Pubkey,
    pub solver: Pubkey,
}

impl From<RemoveSolver> for Instruction {
    fn from(builder: RemoveSolver) -> Self {
        cow_solver_authority_interface::instruction::remove_solver::RemoveSolver {
            program_id: builder.program_id,
            delegate: builder.delegate,
            rent_recipient: builder.rent_recipient,
            settlement_state_pda: find_settlement_state_pda(&builder.settlement_program).0,
            state_pda: find_state_pda(&builder.program_id).0,
            delegate_pda: find_delegate_pda(&builder.program_id, &builder.delegate).0,
            settlement_program: builder.settlement_program,
            solver: builder.solver,
        }
        .into()
    }
}
