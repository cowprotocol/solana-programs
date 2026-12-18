//! `Initialize` instruction builder and parser.
//!
//! Allocates the singleton state PDA (see [`crate::pda::state`]).

use core::mem::size_of;

use solana_instruction::{AccountMeta, Instruction};
use solana_program_error::ProgramError;
use solana_pubkey::Pubkey;

pub use solana_system_interface::program::ID as SYSTEM_PROGRAM_ID;

use super::InstructionInputParsing;
use crate::SolverAuthorityInstruction;

/// The only account allowed to fill `Initialize`'s `payer` slot, so the
/// initial authority can only be set by a previously authorized address.
pub const INITIALIZER: Pubkey =
    solana_pubkey::pubkey!("B6acm3swJK9pJ7fe4i4GQgP7x5A3RndvsdV2bKhcA1i5");

/// Builder for an `Initialize` instruction.
///
/// `payer` funds the state PDA's rent and signs. It must be [`INITIALIZER`]. It
/// is meant to be the transaction's fee payer: the state is created once at
/// deployment and never deallocated, so there's no need for a dedicated
/// funding account separate from whoever pays for the deployment transaction.
///
/// `state_pda` must be the state PDA (see
/// [`crate::pda::state::find_state_pda`]); the program rejects any other
/// address. It's owned by the solver authority program and records `authority`
/// (see [`crate::data::state::StateAccount`]).
///
/// This instruction succeeds only once: a second call fails because the state
/// PDA already exists.
///
/// Wire format: `[discriminator=0, authority (32 bytes)]`, 33 bytes. Required
/// accounts: `[payer (W,S), state_pda (W), system_program (R)]`. The system
/// program must be available for the `CreateAccount` CPI but doesn't need to
/// sit at that specific position.
#[derive(Clone, Debug)]
pub struct Initialize {
    pub program_id: Pubkey,
    pub payer: Pubkey,
    pub state_pda: Pubkey,
    pub authority: Pubkey,
}

impl From<Initialize> for Instruction {
    fn from(builder: Initialize) -> Self {
        let mut data = vec![SolverAuthorityInstruction::Initialize.discriminator()];
        data.extend_from_slice(&builder.authority.to_bytes());
        Instruction {
            program_id: builder.program_id,
            accounts: vec![
                AccountMeta::new(builder.payer, true),
                AccountMeta::new(builder.state_pda, false),
                AccountMeta::new_readonly(SYSTEM_PROGRAM_ID, false),
            ],
            data,
        }
    }
}

/// Parsed inputs of an `Initialize` instruction.
pub struct InitializeInput<'a, A> {
    pub payer: &'a A,
    pub state_pda: &'a A,
    pub authority: Pubkey,
}

impl<'a, A> InstructionInputParsing<'a, A> for InitializeInput<'a, A> {
    const DISCRIMINATOR: SolverAuthorityInstruction = SolverAuthorityInstruction::Initialize;

    fn parse_body(instruction_data: &[u8], accounts: &'a [A]) -> Result<Self, ProgramError> {
        let authority: [u8; size_of::<Pubkey>()] = instruction_data
            .try_into()
            .map_err(|_| ProgramError::InvalidInstructionData)?;
        let authority = Pubkey::new_from_array(authority);

        // Accounts: [payer (W,S), state_pda (W), system_program (R)]. The
        // system program needs to be present for the `CreateAccount` CPI but
        // doesn't need to be referenced directly and can be at any later
        // position.
        let [payer, state_pda, _system, ..] = accounts else {
            return Err(ProgramError::NotEnoughAccountKeys);
        };

        Ok(Self {
            payer,
            state_pda,
            authority,
        })
    }
}

/// Test scaffolding for `Initialize` parsing and handling, shared by this
/// crate's tests and the program's via the `test-fixtures` feature.
#[cfg(any(test, feature = "test-fixtures"))]
pub mod fixtures {
    use super::{Initialize, Instruction, Pubkey};

    /// Number of accounts `Initialize` expects: payer, state PDA, system
    /// program.
    pub const NUM_ACCOUNTS: usize = 3;

    /// `Initialize` instruction data with placeholder addresses, for failure
    /// cases where the actual addresses don't matter.
    pub fn initialize_data() -> Vec<u8> {
        let zero = Pubkey::new_from_array([0; 32]);
        Instruction::from(Initialize {
            program_id: zero,
            payer: zero,
            state_pda: zero,
            authority: zero,
        })
        .data
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::{initialize_data, NUM_ACCOUNTS};
    use super::*;
    use solana_account_view::AccountView;
    use test_fixtures::account_meta::{
        assert_readonly_nonsigner, assert_writable_nonsigner, assert_writable_signer,
    };
    use test_fixtures::account_view::{fake_account, fake_sequential_accounts};
    use test_fixtures::key::pubkey_from_seed;

    #[test]
    fn initialize_input_parses_valid_input() {
        let payer = fake_account(pubkey_from_seed("payer"));
        let state_pda = fake_account(pubkey_from_seed("state pda"));
        let authority = pubkey_from_seed("authority");
        let data = Instruction::from(Initialize {
            program_id: pubkey_from_seed("program id"),
            payer: *payer.address(),
            state_pda: *state_pda.address(),
            authority,
        })
        .data;

        let system_program = fake_account(pubkey_from_seed("system program"));
        let accounts = [payer, state_pda, system_program];

        let InitializeInput {
            payer: parsed_payer,
            state_pda: parsed_state_pda,
            authority: parsed_authority,
        } = InitializeInput::parse(&data, &accounts).expect("parse should succeed");

        assert_eq!(parsed_payer.address(), payer.address());
        assert_eq!(parsed_state_pda.address(), state_pda.address());
        assert_eq!(parsed_authority, authority);
    }

    #[test]
    fn initialize_input_rejects_long_data() {
        let mut data = initialize_data();
        data.push(0); // trailing byte
        let accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            InitializeInput::parse(&data, &accounts).err(),
            Some(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn initialize_input_rejects_short_data() {
        let mut data = initialize_data();
        data.pop(); // one byte short
        let accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            InitializeInput::parse(&data, &accounts).err(),
            Some(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn initialize_input_rejects_missing_accounts() {
        let data = initialize_data();
        let mut accounts: Vec<AccountView> = fake_sequential_accounts::<NUM_ACCOUNTS>().into();
        accounts.pop();
        assert_eq!(
            InitializeInput::parse(&data, &accounts).err(),
            Some(ProgramError::NotEnoughAccountKeys),
        );
    }

    #[test]
    fn instruction_data_regression() {
        let Instruction { data, .. } = Initialize {
            program_id: pubkey_from_seed("program id"),
            payer: pubkey_from_seed("payer"),
            state_pda: pubkey_from_seed("state pda"),
            authority: Pubkey::new_from_array([0x11; 32]),
        }
        .into();

        #[rustfmt::skip]
        let expected: [u8; 1 + size_of::<Pubkey>()] = [
            // discriminator (Initialize = 0)
            0x00,
            // authority
            0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
            0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
            0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
            0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11,
        ];
        assert_eq!(data, expected);
    }

    #[test]
    fn instruction_has_expected_accounts() {
        let payer = pubkey_from_seed("payer");
        let state_pda = pubkey_from_seed("state pda");

        let Instruction { accounts, .. } = Initialize {
            program_id: pubkey_from_seed("program id"),
            payer,
            state_pda,
            authority: pubkey_from_seed("authority"),
        }
        .into();

        assert_eq!(accounts.len(), 3);
        // payer funds the state PDA's rent; state_pda is signed for by the
        // program via PDA seeds; the system program is only referenced.
        assert_writable_signer(&accounts[0], payer);
        assert_writable_nonsigner(&accounts[1], state_pda);
        assert_readonly_nonsigner(&accounts[2], SYSTEM_PROGRAM_ID);
    }
}
