//! Builder for the `AddSolver` instruction.

use cow_settlement_interface::pda::state::find_state_pda as find_settlement_state_pda;
use cow_solver_authority_interface::pda::{delegate::find_delegate_pda, state::find_state_pda};
use solana_instruction::Instruction;
use solana_pubkey::Pubkey;

/// Adds `solver` to the solver list of `settlement_program`, which must be the
/// settlement program the solver authority program was built for. Signed by
/// `delegate`, which must be a delegate allowed to add solvers, and by `payer`,
/// which funds the settlement state's growth.
pub struct AddSolver {
    pub program_id: Pubkey,
    pub settlement_program: Pubkey,
    pub delegate: Pubkey,
    pub payer: Pubkey,
    pub solver: Pubkey,
}

impl From<AddSolver> for Instruction {
    fn from(builder: AddSolver) -> Self {
        cow_solver_authority_interface::instruction::add_solver::AddSolver {
            program_id: builder.program_id,
            delegate: builder.delegate,
            payer: builder.payer,
            settlement_state_pda: find_settlement_state_pda(&builder.settlement_program).0,
            state_pda: find_state_pda(&builder.program_id).0,
            delegate_pda: find_delegate_pda(&builder.program_id, &builder.delegate).0,
            settlement_program: builder.settlement_program,
            solver: builder.solver,
        }
        .into()
    }
}
