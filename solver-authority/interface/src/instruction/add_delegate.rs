//! `AddDelegate` instruction builder and parser.
//!
//! It creates a delegate's PDA (see [`crate::pda::delegate`]), recording what
//! the delegate may do (see [`crate::data::delegate`]). Only the authority may
//! authorize it.

use solana_instruction::{AccountMeta, Instruction};
use solana_program_error::ProgramError;
use solana_pubkey::Pubkey;

pub use solana_system_interface::program::ID as SYSTEM_PROGRAM_ID;

use super::InstructionInputParsing;
use crate::data::delegate::{Permissions, WIDTH_PERMISSIONS};
use crate::SolverAuthorityInstruction;

/// Builder for an `AddDelegate` instruction.
///
/// `authority` authorizes the change and must be the current authority. `payer`
/// funds the delegate PDA's rent.
///
/// `state_pda` must be the state PDA (see
/// [`crate::pda::state::find_state_pda`]) and `delegate_pda` the PDA of
/// `delegate` (see [`crate::pda::delegate::find_delegate_pda`]). Adding a
/// delegate that already exists fails.
///
/// `delegate` is passed as an account rather than in the data so explorers
/// show it alongside the other accounts. The program only uses its address.
///
/// Wire format: `[discriminator=32, can_add, can_remove]`, 3 bytes. Each
/// permission byte is 1 (granted) or 0 (denied); any other permission byte
/// fails with `InvalidInstructionData`.
/// Required accounts: `[authority (S), payer (W,S), state_pda (R),
/// delegate_pda (W), delegate (R), system_program (R)]`. The system program
/// must be available for the `CreateAccount` CPI but doesn't need to sit at
/// that specific position.
#[derive(Clone, Debug)]
pub struct AddDelegate {
    pub program_id: Pubkey,
    pub authority: Pubkey,
    pub payer: Pubkey,
    pub state_pda: Pubkey,
    pub delegate_pda: Pubkey,
    pub delegate: Pubkey,
    pub permissions: Permissions,
}

impl From<AddDelegate> for Instruction {
    fn from(builder: AddDelegate) -> Self {
        let mut data = vec![SolverAuthorityInstruction::AddDelegate.discriminator()];
        data.extend_from_slice(&builder.permissions.encode());
        Instruction {
            program_id: builder.program_id,
            accounts: vec![
                AccountMeta::new_readonly(builder.authority, true),
                AccountMeta::new(builder.payer, true),
                AccountMeta::new_readonly(builder.state_pda, false),
                AccountMeta::new(builder.delegate_pda, false),
                AccountMeta::new_readonly(builder.delegate, false),
                AccountMeta::new_readonly(SYSTEM_PROGRAM_ID, false),
            ],
            data,
        }
    }
}

/// Parsed inputs of an `AddDelegate` instruction.
pub struct AddDelegateInput<'a, A> {
    pub authority: &'a A,
    pub payer: &'a A,
    pub state_pda: &'a A,
    pub delegate_pda: &'a A,
    pub delegate: &'a A,
    pub permissions: Permissions,
}

impl<'a, A> InstructionInputParsing<'a, A> for AddDelegateInput<'a, A> {
    const DISCRIMINATOR: SolverAuthorityInstruction = SolverAuthorityInstruction::AddDelegate;

    fn parse_body(instruction_data: &'a [u8], accounts: &'a [A]) -> Result<Self, ProgramError> {
        let permissions: &[u8; WIDTH_PERMISSIONS] = instruction_data
            .try_into()
            .map_err(|_| ProgramError::InvalidInstructionData)?;
        let permissions =
            Permissions::decode(permissions).ok_or(ProgramError::InvalidInstructionData)?;

        // Accounts: [authority (S), payer (W,S), state_pda (R), delegate_pda (W),
        // delegate (R), system_program (R)]. The system program needs to be
        // present for the `CreateAccount` CPI but doesn't need to be referenced
        // directly and can be at any later position.
        let [authority, payer, state_pda, delegate_pda, delegate, _system, ..] = accounts else {
            return Err(ProgramError::NotEnoughAccountKeys);
        };

        Ok(Self {
            authority,
            payer,
            state_pda,
            delegate_pda,
            delegate,
            permissions,
        })
    }
}

/// Test scaffolding for `AddDelegate` parsing and handling, shared by this
/// crate's tests and the program's via the `test-fixtures` feature.
#[cfg(any(test, feature = "test-fixtures"))]
pub mod fixtures {
    use super::{AddDelegate, Instruction, Permissions, Pubkey};

    /// Number of accounts `AddDelegate` expects: authority, payer, state PDA,
    /// delegate PDA, delegate, system program.
    pub const NUM_ACCOUNTS: usize = 6;

    /// `AddDelegate` instruction data with placeholder addresses and no
    /// permissions, for failure cases where the actual values don't matter.
    pub fn add_delegate_data() -> Vec<u8> {
        let zero = Pubkey::new_from_array([0; 32]);
        Instruction::from(AddDelegate {
            program_id: zero,
            authority: zero,
            payer: zero,
            state_pda: zero,
            delegate_pda: zero,
            delegate: zero,
            permissions: Permissions {
                can_add: false,
                can_remove: false,
            },
        })
        .data
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::{add_delegate_data, NUM_ACCOUNTS};
    use super::*;
    use solana_account_view::AccountView;
    use test_fixtures::account_meta::{
        assert_readonly_nonsigner, assert_readonly_signer, assert_writable_nonsigner,
        assert_writable_signer,
    };
    use test_fixtures::account_view::{fake_account, fake_sequential_accounts};
    use test_fixtures::key::pubkey_from_seed;

    #[test]
    fn add_delegate_input_parses_valid_input() {
        let authority = fake_account(pubkey_from_seed("authority"));
        let payer = fake_account(pubkey_from_seed("payer"));
        let state_pda = fake_account(pubkey_from_seed("state pda"));
        let delegate_pda = fake_account(pubkey_from_seed("delegate pda"));
        let delegate = fake_account(pubkey_from_seed("delegate"));
        let permissions = Permissions {
            can_add: false,
            can_remove: true,
        };
        let data = Instruction::from(AddDelegate {
            program_id: pubkey_from_seed("program id"),
            authority: *authority.address(),
            payer: *payer.address(),
            state_pda: *state_pda.address(),
            delegate_pda: *delegate_pda.address(),
            delegate: *delegate.address(),
            permissions: permissions.clone(),
        })
        .data;
        let system_program = fake_account(pubkey_from_seed("system program"));
        let accounts = [
            authority,
            payer,
            state_pda,
            delegate_pda,
            delegate,
            system_program,
        ];

        let AddDelegateInput {
            authority: parsed_authority,
            payer: parsed_payer,
            state_pda: parsed_state_pda,
            delegate_pda: parsed_delegate_pda,
            delegate: parsed_delegate,
            permissions: parsed_permissions,
        } = AddDelegateInput::parse(&data, &accounts).expect("parse should succeed");

        assert_eq!(parsed_authority.address(), authority.address());
        assert_eq!(parsed_payer.address(), payer.address());
        assert_eq!(parsed_state_pda.address(), state_pda.address());
        assert_eq!(parsed_delegate_pda.address(), delegate_pda.address());
        assert_eq!(parsed_delegate.address(), delegate.address());
        assert_eq!(parsed_permissions, permissions);
    }

    #[test]
    fn add_delegate_input_parses_every_permission_set() {
        let accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        for (can_add, can_remove) in [(false, false), (true, false), (false, true), (true, true)] {
            let permissions = Permissions {
                can_add,
                can_remove,
            };
            // Discriminator (AddDelegate = 32), then the permissions.
            let data = [0x20, u8::from(can_add), u8::from(can_remove)];
            let input = AddDelegateInput::parse(&data, &accounts).expect("parse should succeed");
            assert_eq!(input.permissions, permissions);
        }
    }

    #[test]
    fn add_delegate_input_rejects_invalid_permissions() {
        let accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        // Discriminator (AddDelegate = 32), then the permissions.
        for data in [[0x20, 0x02, 0x01], [0x20, 0x01, 0x02]] {
            assert_eq!(
                AddDelegateInput::parse(&data, &accounts).err(),
                Some(ProgramError::InvalidInstructionData),
                "data {data:02x?}",
            );
        }
    }

    #[test]
    fn add_delegate_input_rejects_long_data() {
        let mut data = add_delegate_data();
        data.push(0);
        let accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            AddDelegateInput::parse(&data, &accounts).err(),
            Some(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn add_delegate_input_rejects_short_data() {
        let mut data = add_delegate_data();
        data.pop();
        let accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            AddDelegateInput::parse(&data, &accounts).err(),
            Some(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn add_delegate_input_rejects_missing_accounts() {
        let data = add_delegate_data();
        let mut accounts: Vec<AccountView> = fake_sequential_accounts::<NUM_ACCOUNTS>().into();
        accounts.pop();
        assert_eq!(
            AddDelegateInput::parse(&data, &accounts).err(),
            Some(ProgramError::NotEnoughAccountKeys),
        );
    }

    #[test]
    fn instruction_data_regression() {
        let Instruction { data, .. } = AddDelegate {
            program_id: pubkey_from_seed("program id"),
            authority: pubkey_from_seed("authority"),
            payer: pubkey_from_seed("payer"),
            state_pda: pubkey_from_seed("state pda"),
            delegate_pda: pubkey_from_seed("delegate pda"),
            delegate: pubkey_from_seed("delegate"),
            permissions: Permissions {
                can_add: true,
                can_remove: false,
            },
        }
        .into();

        #[rustfmt::skip]
        let expected: [u8; 3] = [
            // discriminator (AddDelegate = 32)
            0x20,
            // permissions (can_add, not can_remove)
            0x01, 0x00,
        ];
        assert_eq!(data, expected);
    }

    #[test]
    fn instruction_has_expected_accounts() {
        let authority = pubkey_from_seed("authority");
        let payer = pubkey_from_seed("payer");
        let state_pda = pubkey_from_seed("state pda");
        let delegate_pda = pubkey_from_seed("delegate pda");
        let delegate = pubkey_from_seed("delegate");

        let Instruction { accounts, .. } = AddDelegate {
            program_id: pubkey_from_seed("program id"),
            authority,
            payer,
            state_pda,
            delegate_pda,
            delegate,
            permissions: Permissions {
                can_add: true,
                can_remove: true,
            },
        }
        .into();

        assert_eq!(accounts.len(), 6);
        // The authority only signs; the payer funds the delegate PDA, which the
        // program signs for via PDA seeds; the state PDA is only read; the
        // delegate is only referenced.
        assert_readonly_signer(&accounts[0], authority);
        assert_writable_signer(&accounts[1], payer);
        assert_readonly_nonsigner(&accounts[2], state_pda);
        assert_writable_nonsigner(&accounts[3], delegate_pda);
        assert_readonly_nonsigner(&accounts[4], delegate);
        assert_readonly_nonsigner(&accounts[5], SYSTEM_PROGRAM_ID);
    }
}
