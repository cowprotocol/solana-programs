//! `RemoveSolver` instruction builder and parser.
//!
//! It removes a solver from the settlement program by calling the settlement
//! program's own `RemoveSolver`, signed by the state PDA. Only a delegate
//! allowed to remove solvers may authorize it.
//!
//! The instruction data and the first three accounts are exactly those of the
//! settlement program's `RemoveSolver` (see
//! [`cow_settlement_interface::instruction::remove_solver`]), with the delegate
//! in place of the solver authority, and are decoded by the settlement
//! program's own parser. The accounts only this program needs come after them.

use solana_instruction::{AccountMeta, Instruction};
use solana_program_error::ProgramError;
use solana_pubkey::Pubkey;

use cow_settlement_interface::instruction::{
    remove_solver::RemoveSolverInput as SettlementRemoveSolverInput,
    InstructionInputParsing as SettlementInstructionInputParsing,
};

use super::InstructionInputParsing;
use crate::SolverAuthorityInstruction;

/// Builder for a `RemoveSolver` instruction.
///
/// `delegate` authorizes the change and must be a delegate allowed to remove
/// solvers; it signs but doesn't receive anything. `rent_recipient` receives
/// the rent freed in the settlement state. `solver` is removed from the
/// settlement program's solver list; removing one that isn't present fails.
///
/// `settlement_state_pda` must be the settlement program's state PDA (see
/// [`cow_settlement_interface::pda::state::find_state_pda`]) and
/// `settlement_program` the settlement program this program was built for.
/// `state_pda` must be the state PDA (see
/// [`crate::pda::state::find_state_pda`]) and `delegate_pda` the PDA of
/// `delegate` (see [`crate::pda::delegate::find_delegate_pda`]).
///
/// Wire format: `[discriminator=9, solver (32 bytes)]`.
/// Required accounts: `[delegate (S), rent_recipient (W),
/// settlement_state_pda (W), state_pda (R), delegate_pda (R),
/// settlement_program (R)]`.
/// The wire format matches the data needed to remove a solver in the
/// settlement program exactly. The first three accounts also match, but there
/// are extra accounts only needed by this program after them.
#[derive(Clone, Debug)]
pub struct RemoveSolver {
    pub program_id: Pubkey,
    pub delegate: Pubkey,
    pub rent_recipient: Pubkey,
    pub settlement_state_pda: Pubkey,
    pub state_pda: Pubkey,
    pub delegate_pda: Pubkey,
    pub settlement_program: Pubkey,
    pub solver: Pubkey,
}

impl From<RemoveSolver> for Instruction {
    fn from(builder: RemoveSolver) -> Self {
        let mut data = vec![SolverAuthorityInstruction::RemoveSolver.discriminator()];
        data.extend_from_slice(&builder.solver.to_bytes());
        Instruction {
            program_id: builder.program_id,
            accounts: vec![
                AccountMeta::new_readonly(builder.delegate, true),
                AccountMeta::new(builder.rent_recipient, false),
                AccountMeta::new(builder.settlement_state_pda, false),
                AccountMeta::new_readonly(builder.state_pda, false),
                AccountMeta::new_readonly(builder.delegate_pda, false),
                AccountMeta::new_readonly(builder.settlement_program, false),
            ],
            data,
        }
    }
}

/// Parsed inputs of a `RemoveSolver` instruction.
pub struct RemoveSolverInput<'a, A> {
    pub delegate: &'a A,
    pub rent_recipient: &'a A,
    pub settlement_state_pda: &'a A,
    pub state_pda: &'a A,
    pub delegate_pda: &'a A,
    pub settlement_program: &'a A,
    pub solver: Pubkey,
}

impl<'a, A> InstructionInputParsing<'a, A> for RemoveSolverInput<'a, A> {
    const DISCRIMINATOR: SolverAuthorityInstruction = SolverAuthorityInstruction::RemoveSolver;

    fn parse_body(instruction_data: &'a [u8], accounts: &'a [A]) -> Result<Self, ProgramError> {
        let SettlementRemoveSolverInput {
            authority: delegate,
            rent_recipient,
            state_pda: settlement_state_pda,
            solver,
        } = SettlementRemoveSolverInput::parse_body(instruction_data, accounts)?;

        // Accounts: the settlement program's `RemoveSolver` ones, [delegate
        // (S), rent_recipient (W), settlement_state_pda (W)], then [state_pda
        // (R), delegate_pda (R), settlement_program (R)].
        let [_, _, _, state_pda, delegate_pda, settlement_program, ..] = accounts else {
            return Err(ProgramError::NotEnoughAccountKeys);
        };

        Ok(Self {
            delegate,
            rent_recipient,
            settlement_state_pda,
            state_pda,
            delegate_pda,
            settlement_program,
            solver,
        })
    }
}

/// Test scaffolding for `RemoveSolver` parsing and handling, shared by this
/// crate's tests and the program's via the `test-fixtures` feature.
#[cfg(any(test, feature = "test-fixtures"))]
pub mod fixtures {
    use super::{Instruction, Pubkey, RemoveSolver};

    /// Number of accounts `RemoveSolver` expects.
    pub const NUM_ACCOUNTS: usize = 6;

    /// `RemoveSolver` instruction data with placeholder addresses, for failure
    /// cases where the actual addresses don't matter.
    pub fn remove_solver_data() -> Vec<u8> {
        let zero = Pubkey::new_from_array([0; 32]);
        Instruction::from(RemoveSolver {
            program_id: zero,
            delegate: zero,
            rent_recipient: zero,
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
    use super::fixtures::{remove_solver_data, NUM_ACCOUNTS};
    use super::*;
    use cow_settlement_interface::instruction::remove_solver::RemoveSolver as SettlementRemoveSolver;
    use cow_settlement_interface::SettlementInstruction;
    use solana_account_view::AccountView;
    use test_fixtures::account_meta::{
        assert_readonly_nonsigner, assert_readonly_signer, assert_writable_nonsigner,
    };
    use test_fixtures::account_view::{fake_account, fake_sequential_accounts};
    use test_fixtures::key::pubkey_from_seed;

    /// A `RemoveSolver` with a distinct address in every field.
    fn sample_remove_solver() -> RemoveSolver {
        RemoveSolver {
            program_id: pubkey_from_seed("sample_remove_solver's program id"),
            delegate: pubkey_from_seed("sample_remove_solver's delegate"),
            rent_recipient: pubkey_from_seed("sample_remove_solver's rent recipient"),
            settlement_state_pda: pubkey_from_seed("sample_remove_solver's settlement state pda"),
            state_pda: pubkey_from_seed("sample_remove_solver's state pda"),
            delegate_pda: pubkey_from_seed("sample_remove_solver's delegate pda"),
            settlement_program: pubkey_from_seed("sample_remove_solver's settlement program"),
            solver: pubkey_from_seed("sample_remove_solver's solver"),
        }
    }

    #[test]
    fn remove_solver_input_parses_valid_input() {
        let delegate = fake_account(pubkey_from_seed("delegate"));
        let rent_recipient = fake_account(pubkey_from_seed("rent recipient"));
        let settlement_state_pda = fake_account(pubkey_from_seed("settlement state pda"));
        let state_pda = fake_account(pubkey_from_seed("state pda"));
        let delegate_pda = fake_account(pubkey_from_seed("delegate pda"));
        let settlement_program = fake_account(pubkey_from_seed("settlement program"));
        let solver = pubkey_from_seed("solver");

        let data = Instruction::from(RemoveSolver {
            program_id: pubkey_from_seed("program id"),
            delegate: *delegate.address(),
            rent_recipient: *rent_recipient.address(),
            settlement_state_pda: *settlement_state_pda.address(),
            state_pda: *state_pda.address(),
            delegate_pda: *delegate_pda.address(),
            settlement_program: *settlement_program.address(),
            solver,
        })
        .data;
        let accounts = [
            delegate,
            rent_recipient,
            settlement_state_pda,
            state_pda,
            delegate_pda,
            settlement_program,
        ];

        let RemoveSolverInput {
            delegate: parsed_delegate,
            rent_recipient: parsed_rent_recipient,
            settlement_state_pda: parsed_settlement_state_pda,
            state_pda: parsed_state_pda,
            delegate_pda: parsed_delegate_pda,
            settlement_program: parsed_settlement_program,
            solver: parsed_solver,
        } = RemoveSolverInput::parse(&data, &accounts).expect("parse should succeed");

        assert_eq!(parsed_delegate.address(), delegate.address());
        assert_eq!(parsed_rent_recipient.address(), rent_recipient.address());
        assert_eq!(
            parsed_settlement_state_pda.address(),
            settlement_state_pda.address()
        );
        assert_eq!(parsed_state_pda.address(), state_pda.address());
        assert_eq!(parsed_delegate_pda.address(), delegate_pda.address());
        assert_eq!(
            parsed_settlement_program.address(),
            settlement_program.address()
        );
        assert_eq!(parsed_solver, solver);
    }

    #[test]
    fn remove_solver_input_rejects_long_data() {
        let mut data = remove_solver_data();
        data.push(42);
        let accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            RemoveSolverInput::parse(&data, &accounts).err(),
            Some(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn remove_solver_input_rejects_short_data() {
        let mut data = remove_solver_data();
        data.pop();
        let accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            RemoveSolverInput::parse(&data, &accounts).err(),
            Some(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn remove_solver_input_rejects_missing_accounts() {
        let data = remove_solver_data();
        let mut accounts: Vec<AccountView> = fake_sequential_accounts::<NUM_ACCOUNTS>().into();
        accounts.pop();
        assert_eq!(
            RemoveSolverInput::parse(&data, &accounts).err(),
            Some(ProgramError::NotEnoughAccountKeys),
        );
    }

    #[test]
    fn instruction_data_regression() {
        let mut builder = sample_remove_solver();
        builder.solver = Pubkey::new_from_array([0x11; 32]);
        let Instruction { data, .. } = builder.into();

        #[rustfmt::skip]
        let expected: [u8; 1 + 32] = [
            // discriminator (RemoveSolver = 9)
            0x09,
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
        let builder = sample_remove_solver();
        let Instruction { accounts, .. } = builder.clone().into();

        assert_eq!(accounts.len(), NUM_ACCOUNTS);
        // The delegate authorizes the change; the rent recipient and the
        // settlement state are written; the remaining accounts are only read.
        assert_readonly_signer(&accounts[0], builder.delegate);
        assert_writable_nonsigner(&accounts[1], builder.rent_recipient);
        assert_writable_nonsigner(&accounts[2], builder.settlement_state_pda);
        assert_readonly_nonsigner(&accounts[3], builder.state_pda);
        assert_readonly_nonsigner(&accounts[4], builder.delegate_pda);
        assert_readonly_nonsigner(&accounts[5], builder.settlement_program);
    }

    #[test]
    fn discriminator_matches_settlement() {
        assert_eq!(
            SolverAuthorityInstruction::RemoveSolver.discriminator(),
            SettlementInstruction::RemoveSolver.discriminator(),
        );
    }

    #[test]
    fn instruction_extends_the_settlement_remove_solver() {
        let builder = sample_remove_solver();
        let ours = Instruction::from(builder.clone());
        let settlement = Instruction::from(SettlementRemoveSolver {
            program_id: builder.settlement_program,
            authority: builder.delegate,
            rent_recipient: builder.rent_recipient,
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
        let builder = sample_remove_solver();
        let Instruction { data, accounts, .. } = builder.clone().into();

        let SettlementRemoveSolverInput {
            authority,
            rent_recipient,
            state_pda,
            solver,
        } = SettlementRemoveSolverInput::parse(&data, &accounts).expect("parse should succeed");

        assert_eq!(authority.pubkey, builder.delegate);
        assert_eq!(rent_recipient.pubkey, builder.rent_recipient);
        assert_eq!(state_pda.pubkey, builder.settlement_state_pda);
        assert_eq!(solver, builder.solver);
    }
}
