//! `AddSolver` instruction builder and parser.
//!
//! It adds a solver to the settlement program by calling the settlement
//! program's own `AddSolver`, signed by the state PDA. Only a delegate allowed
//! to add solvers may authorize it.
//!
//! The instruction data and the first four accounts are exactly those of the
//! settlement program's `AddSolver` (see
//! [`cow_settlement_interface::instruction::add_solver`]), with the delegate in
//! place of the solver authority, and are decoded by the settlement program's
//! own parser. The accounts only this program needs come after them.

use solana_instruction::{AccountMeta, Instruction};
use solana_program_error::ProgramError;
use solana_pubkey::Pubkey;

use cow_settlement_interface::instruction::{
    add_solver::AddSolverInput as SettlementAddSolverInput,
    InstructionInputParsing as SettlementInstructionInputParsing,
};
pub use solana_system_interface::program::ID as SYSTEM_PROGRAM_ID;

use super::InstructionInputParsing;
use crate::SolverAuthorityInstruction;

/// Builder for an `AddSolver` instruction.
///
/// `delegate` authorizes the change and must be a delegate allowed to add
/// solvers; it signs but doesn't pay. `payer` funds the growth of the
/// settlement state and signs. `solver` is added to the settlement program's
/// solver list; adding one already present fails.
///
/// `settlement_program` is the settlement program to add the solver to; any
/// program is called, so it's up to the caller to pass a settlement program.
/// `settlement_state_pda` must be its state PDA (see
/// [`cow_settlement_interface::pda::state::find_state_pda`]).
/// `state_pda` must be the state PDA (see
/// [`crate::pda::state::find_state_pda`]) and `delegate_pda` the PDA of
/// `delegate` (see [`crate::pda::delegate::find_delegate_pda`]).
///
/// Wire format: `[discriminator=8, solver (32 bytes)]`.
/// Required accounts: `[delegate (S), payer (W,S), settlement_state_pda (W),
/// system_program (R), state_pda (R), delegate_pda (R), settlement_program
/// (R)]`.
/// The wire format matches the data needed to add a new solver in the
/// settlement program exactly. The first four accounts also match, but there
/// are extra accounts only needed by this program after them. Unlike in the
/// settlement program, the system program is mandatorily specified as the
/// fourth account.
#[derive(Clone, Debug)]
pub struct AddSolver {
    pub program_id: Pubkey,
    pub delegate: Pubkey,
    pub payer: Pubkey,
    pub settlement_state_pda: Pubkey,
    pub state_pda: Pubkey,
    pub delegate_pda: Pubkey,
    pub settlement_program: Pubkey,
    pub solver: Pubkey,
}

impl From<AddSolver> for Instruction {
    fn from(builder: AddSolver) -> Self {
        let mut data = vec![SolverAuthorityInstruction::AddSolver.discriminator()];
        data.extend_from_slice(&builder.solver.to_bytes());
        Instruction {
            program_id: builder.program_id,
            accounts: vec![
                AccountMeta::new_readonly(builder.delegate, true),
                AccountMeta::new(builder.payer, true),
                AccountMeta::new(builder.settlement_state_pda, false),
                AccountMeta::new_readonly(SYSTEM_PROGRAM_ID, false),
                AccountMeta::new_readonly(builder.state_pda, false),
                AccountMeta::new_readonly(builder.delegate_pda, false),
                AccountMeta::new_readonly(builder.settlement_program, false),
            ],
            data,
        }
    }
}

/// Parsed inputs of an `AddSolver` instruction.
pub struct AddSolverInput<'a, A> {
    pub delegate: &'a A,
    pub payer: &'a A,
    pub settlement_state_pda: &'a A,
    pub system_program: &'a A,
    pub state_pda: &'a A,
    pub delegate_pda: &'a A,
    pub settlement_program: &'a A,
    pub solver: Pubkey,
}

impl<'a, A> InstructionInputParsing<'a, A> for AddSolverInput<'a, A> {
    const DISCRIMINATOR: SolverAuthorityInstruction = SolverAuthorityInstruction::AddSolver;

    fn parse_body(instruction_data: &'a [u8], accounts: &'a [A]) -> Result<Self, ProgramError> {
        let SettlementAddSolverInput {
            authority: delegate,
            payer,
            state_pda: settlement_state_pda,
            solver,
        } = SettlementAddSolverInput::parse_body(instruction_data, accounts)?;

        // Accounts: the settlement program's `AddSolver` ones, [delegate (S),
        // payer (W,S), settlement_state_pda (W), system_program (R)], then
        // [state_pda (R), delegate_pda (R), settlement_program (R)].
        let [_, _, _, system_program, state_pda, delegate_pda, settlement_program, ..] = accounts
        else {
            return Err(ProgramError::NotEnoughAccountKeys);
        };

        Ok(Self {
            delegate,
            payer,
            settlement_state_pda,
            system_program,
            state_pda,
            delegate_pda,
            settlement_program,
            solver,
        })
    }
}

/// Test scaffolding for `AddSolver` parsing and handling, shared by this
/// crate's tests and the program's via the `test-fixtures` feature.
#[cfg(any(test, feature = "test-fixtures"))]
pub mod fixtures {
    use super::{AddSolver, Instruction, Pubkey};

    /// Number of accounts `AddSolver` expects.
    pub const NUM_ACCOUNTS: usize = 7;

    /// `AddSolver` instruction data with placeholder addresses, for failure
    /// cases where the actual addresses don't matter.
    pub fn add_solver_data() -> Vec<u8> {
        let zero = Pubkey::new_from_array([0; 32]);
        Instruction::from(AddSolver {
            program_id: zero,
            delegate: zero,
            payer: zero,
            settlement_state_pda: zero,
            state_pda: zero,
            delegate_pda: zero,
            settlement_program: zero,
            solver: zero,
        })
        .data
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::{add_solver_data, NUM_ACCOUNTS};
    use super::*;
    use cow_settlement_interface::instruction::add_solver::AddSolver as SettlementAddSolver;
    use cow_settlement_interface::SettlementInstruction;
    use solana_account_view::AccountView;
    use test_fixtures::account_meta::{
        assert_readonly_nonsigner, assert_readonly_signer, assert_writable_nonsigner,
        assert_writable_signer,
    };
    use test_fixtures::account_view::{fake_account, fake_sequential_accounts};
    use test_fixtures::key::pubkey_from_seed;

    /// An `AddSolver` with a distinct address in every field.
    fn sample_add_solver() -> AddSolver {
        AddSolver {
            program_id: pubkey_from_seed("sample_add_solver's program id"),
            delegate: pubkey_from_seed("sample_add_solver's delegate"),
            payer: pubkey_from_seed("sample_add_solver's payer"),
            settlement_state_pda: pubkey_from_seed("sample_add_solver's settlement state pda"),
            state_pda: pubkey_from_seed("sample_add_solver's state pda"),
            delegate_pda: pubkey_from_seed("sample_add_solver's delegate pda"),
            settlement_program: pubkey_from_seed("sample_add_solver's settlement program"),
            solver: pubkey_from_seed("sample_add_solver's solver"),
        }
    }

    #[test]
    fn add_solver_input_parses_valid_input() {
        let delegate = fake_account(pubkey_from_seed("delegate"));
        let payer = fake_account(pubkey_from_seed("payer"));
        let settlement_state_pda = fake_account(pubkey_from_seed("settlement state pda"));
        let system_program = fake_account(pubkey_from_seed("system program"));
        let state_pda = fake_account(pubkey_from_seed("state pda"));
        let delegate_pda = fake_account(pubkey_from_seed("delegate pda"));
        let settlement_program = fake_account(pubkey_from_seed("settlement program"));
        let solver = pubkey_from_seed("solver");

        let data = Instruction::from(AddSolver {
            program_id: pubkey_from_seed("program id"),
            delegate: *delegate.address(),
            payer: *payer.address(),
            settlement_state_pda: *settlement_state_pda.address(),
            state_pda: *state_pda.address(),
            delegate_pda: *delegate_pda.address(),
            settlement_program: *settlement_program.address(),
            solver,
        })
        .data;
        let accounts = [
            delegate,
            payer,
            settlement_state_pda,
            system_program,
            state_pda,
            delegate_pda,
            settlement_program,
        ];

        let AddSolverInput {
            delegate: parsed_delegate,
            payer: parsed_payer,
            settlement_state_pda: parsed_settlement_state_pda,
            system_program: parsed_system_program,
            state_pda: parsed_state_pda,
            delegate_pda: parsed_delegate_pda,
            settlement_program: parsed_settlement_program,
            solver: parsed_solver,
        } = AddSolverInput::parse(&data, &accounts).expect("parse should succeed");

        assert_eq!(parsed_delegate.address(), delegate.address());
        assert_eq!(parsed_payer.address(), payer.address());
        assert_eq!(
            parsed_settlement_state_pda.address(),
            settlement_state_pda.address()
        );
        assert_eq!(parsed_system_program.address(), system_program.address());
        assert_eq!(parsed_state_pda.address(), state_pda.address());
        assert_eq!(parsed_delegate_pda.address(), delegate_pda.address());
        assert_eq!(
            parsed_settlement_program.address(),
            settlement_program.address()
        );
        assert_eq!(parsed_solver, solver);
    }

    #[test]
    fn add_solver_input_rejects_long_data() {
        let mut data = add_solver_data();
        data.push(42);
        let accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            AddSolverInput::parse(&data, &accounts).err(),
            Some(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn add_solver_input_rejects_short_data() {
        let mut data = add_solver_data();
        data.pop();
        let accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            AddSolverInput::parse(&data, &accounts).err(),
            Some(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn add_solver_input_rejects_missing_accounts() {
        let data = add_solver_data();
        let mut accounts: Vec<AccountView> = fake_sequential_accounts::<NUM_ACCOUNTS>().into();
        accounts.pop();
        assert_eq!(
            AddSolverInput::parse(&data, &accounts).err(),
            Some(ProgramError::NotEnoughAccountKeys),
        );
    }

    #[test]
    fn instruction_data_regression() {
        let mut builder = sample_add_solver();
        builder.solver = Pubkey::new_from_array([0x11; 32]);
        let Instruction { data, .. } = builder.into();

        #[rustfmt::skip]
        let expected: [u8; 1 + 32] = [
            // discriminator (AddSolver = 8)
            0x08,
            // solver
            0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
            0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
            0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
            0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
        ];
        assert_eq!(data, expected);
    }

    #[test]
    fn instruction_has_expected_accounts() {
        let builder = sample_add_solver();
        let Instruction { accounts, .. } = builder.clone().into();

        assert_eq!(accounts.len(), NUM_ACCOUNTS);
        // The delegate authorizes the change; the payer funds the settlement
        // state's growth, which is written; the remaining accounts are only
        // read, or forwarded to the settlement program.
        assert_readonly_signer(&accounts[0], builder.delegate);
        assert_writable_signer(&accounts[1], builder.payer);
        assert_writable_nonsigner(&accounts[2], builder.settlement_state_pda);
        assert_readonly_nonsigner(&accounts[3], SYSTEM_PROGRAM_ID);
        assert_readonly_nonsigner(&accounts[4], builder.state_pda);
        assert_readonly_nonsigner(&accounts[5], builder.delegate_pda);
        assert_readonly_nonsigner(&accounts[6], builder.settlement_program);
    }

    #[test]
    fn discriminator_matches_settlement() {
        assert_eq!(
            SolverAuthorityInstruction::AddSolver.discriminator(),
            SettlementInstruction::AddSolver.discriminator(),
        );
    }

    #[test]
    fn instruction_extends_the_settlement_add_solver() {
        let builder = sample_add_solver();
        let ours = Instruction::from(builder.clone());
        let settlement = Instruction::from(SettlementAddSolver {
            program_id: builder.settlement_program,
            authority: builder.delegate,
            payer: builder.payer,
            state_pda: builder.settlement_state_pda,
            solver: builder.solver,
        });

        assert_eq!(ours.data, settlement.data);
        assert_eq!(
            ours.accounts[..settlement.accounts.len()],
            settlement.accounts
        );
    }

    #[test]
    fn settlement_parser_decodes_the_instruction() {
        let builder = sample_add_solver();
        let Instruction { data, accounts, .. } = builder.clone().into();

        let SettlementAddSolverInput {
            authority,
            payer,
            state_pda,
            solver,
        } = SettlementAddSolverInput::parse(&data, &accounts).expect("parse should succeed");

        assert_eq!(authority.pubkey, builder.delegate);
        assert_eq!(payer.pubkey, builder.payer);
        assert_eq!(state_pda.pubkey, builder.settlement_state_pda);
        assert_eq!(solver, builder.solver);
    }
}
