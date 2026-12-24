//! `TransferAuthority` instruction builder and parser.
//!
//! It transfers the authority recorded in the state PDA to another account in a
//! single step: the current authority names the new one, and the state is
//! updated immediately.

use solana_instruction::{AccountMeta, Instruction};
use solana_program_error::ProgramError;
use solana_pubkey::Pubkey;

use super::InstructionInputParsing;
use crate::SolverAuthorityInstruction;

/// Builder for a `TransferAuthority` instruction.
///
/// `authority` authorizes the transfer and must sign; it must be the current
/// authority. After execution, `new_authority` becomes the authority.
///
/// `state_pda` must be the state PDA (see
/// [`crate::pda::state::find_state_pda`]).
///
/// `new_authority` is passed as an account rather than in the data so explorers
/// show it alongside the other accounts. The program never reads or checks it.
///
/// Wire format: `[discriminator=7]`.
/// Required accounts: `[authority (S), state_pda (W), new_authority]`.
#[derive(Clone, Debug)]
pub struct TransferAuthority {
    pub program_id: Pubkey,
    pub authority: Pubkey,
    pub state_pda: Pubkey,
    pub new_authority: Pubkey,
}

impl From<TransferAuthority> for Instruction {
    fn from(builder: TransferAuthority) -> Self {
        Instruction {
            program_id: builder.program_id,
            accounts: vec![
                AccountMeta::new_readonly(builder.authority, true),
                AccountMeta::new(builder.state_pda, false),
                AccountMeta::new_readonly(builder.new_authority, false),
            ],
            data: vec![SolverAuthorityInstruction::TransferAuthority.discriminator()],
        }
    }
}

/// Parsed inputs of a `TransferAuthority` instruction.
pub struct TransferAuthorityInput<'a, A> {
    pub authority: &'a A,
    pub state_pda: &'a A,
    pub new_authority: &'a A,
}

impl<'a, A> InstructionInputParsing<'a, A> for TransferAuthorityInput<'a, A> {
    const DISCRIMINATOR: SolverAuthorityInstruction = SolverAuthorityInstruction::TransferAuthority;

    fn parse_body(instruction_data: &'a [u8], accounts: &'a [A]) -> Result<Self, ProgramError> {
        if !instruction_data.is_empty() {
            return Err(ProgramError::InvalidInstructionData);
        }

        // Accounts: [authority (S), state_pda (W), new_authority].
        let [authority, state_pda, new_authority, ..] = accounts else {
            return Err(ProgramError::NotEnoughAccountKeys);
        };

        Ok(Self {
            authority,
            state_pda,
            new_authority,
        })
    }
}

/// Test scaffolding for `TransferAuthority` parsing and handling, shared by
/// this crate's tests and the program's via the `test-fixtures` feature.
#[cfg(any(test, feature = "test-fixtures"))]
pub mod fixtures {
    use super::{Instruction, Pubkey, TransferAuthority};

    /// Number of accounts `TransferAuthority` expects: the authority, the
    /// state PDA, and the new authority.
    pub const NUM_ACCOUNTS: usize = 3;

    /// `TransferAuthority` instruction data with placeholder addresses, for
    /// failure cases where the actual addresses don't matter.
    pub fn transfer_authority_data() -> Vec<u8> {
        let zero = Pubkey::new_from_array([0; 32]);
        Instruction::from(TransferAuthority {
            program_id: zero,
            authority: zero,
            state_pda: zero,
            new_authority: zero,
        })
        .data
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::{transfer_authority_data, NUM_ACCOUNTS};
    use super::*;
    use solana_account_view::AccountView;
    use test_fixtures::account_meta::{
        assert_readonly_nonsigner, assert_readonly_signer, assert_writable_nonsigner,
    };
    use test_fixtures::account_view::{fake_account, fake_sequential_accounts};
    use test_fixtures::key::pubkey_from_seed;

    #[test]
    fn transfer_authority_input_parses_valid_input() {
        let authority = fake_account(pubkey_from_seed("authority"));
        let state_pda = fake_account(pubkey_from_seed("state pda"));
        let new_authority = fake_account(pubkey_from_seed("new authority"));
        let data = Instruction::from(TransferAuthority {
            program_id: pubkey_from_seed("program id"),
            authority: *authority.address(),
            state_pda: *state_pda.address(),
            new_authority: *new_authority.address(),
        })
        .data;
        let accounts = [authority, state_pda, new_authority];

        let TransferAuthorityInput {
            authority: parsed_authority,
            state_pda: parsed_state_pda,
            new_authority: parsed_new_authority,
        } = TransferAuthorityInput::parse(&data, &accounts).expect("parse should succeed");

        assert_eq!(parsed_authority.address(), authority.address());
        assert_eq!(parsed_state_pda.address(), state_pda.address());
        assert_eq!(parsed_new_authority.address(), new_authority.address());
    }

    #[test]
    fn transfer_authority_input_rejects_long_data() {
        let mut data = transfer_authority_data();
        data.push(0); // trailing byte
        let accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            TransferAuthorityInput::parse(&data, &accounts).err(),
            Some(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn transfer_authority_input_rejects_missing_accounts() {
        let data = transfer_authority_data();
        let mut accounts: Vec<AccountView> = fake_sequential_accounts::<NUM_ACCOUNTS>().into();
        accounts.pop();
        assert_eq!(
            TransferAuthorityInput::parse(&data, &accounts).err(),
            Some(ProgramError::NotEnoughAccountKeys),
        );
    }

    #[test]
    fn instruction_data_regression() {
        let Instruction { data, .. } = TransferAuthority {
            program_id: pubkey_from_seed("program id"),
            authority: pubkey_from_seed("authority"),
            state_pda: pubkey_from_seed("state pda"),
            new_authority: pubkey_from_seed("new authority"),
        }
        .into();

        let expected: [u8; 1] = [
            // discriminator (TransferAuthority = 7)
            0x07,
        ];
        assert_eq!(data, expected);
    }

    #[test]
    fn instruction_has_expected_accounts() {
        let authority = pubkey_from_seed("authority");
        let state_pda = pubkey_from_seed("state pda");
        let new_authority = pubkey_from_seed("new authority");

        let Instruction { accounts, .. } = TransferAuthority {
            program_id: pubkey_from_seed("program id"),
            authority,
            state_pda,
            new_authority,
        }
        .into();

        assert_eq!(accounts.len(), 3);
        // The authority only signs; the state PDA is rewritten in place; the
        // new authority is only referenced.
        assert_readonly_signer(&accounts[0], authority);
        assert_writable_nonsigner(&accounts[1], state_pda);
        assert_readonly_nonsigner(&accounts[2], new_authority);
    }
}
