//! `RemoveDelegate` instruction builder and parser.
//!
//! It closes a delegate's PDA (see [`crate::pda::delegate`]) and sends its rent
//! to a recipient. Only the authority may authorize it.

use solana_instruction::{AccountMeta, Instruction};
use solana_program_error::ProgramError;
use solana_pubkey::Pubkey;

use super::InstructionInputParsing;
use crate::SolverAuthorityInstruction;

/// Builder for a `RemoveDelegate` instruction.
///
/// `authority` authorizes the change and must be the current authority; it
/// signs. `rent_recipient` receives the lamports of `delegate_pda`, the PDA of
/// `delegate` (see [`crate::pda::delegate::find_delegate_pda`]). If
/// `delegate_pda` belongs to a delegate other than `delegate`, the instruction
/// fails with `InvalidArgument`.
///
/// `delegate` is passed as a sanity check to which delegate is being removed.
/// Also, it's an account, so explorers show which delegate is being removed.
///
/// `state_pda` must be the state PDA (see
/// [`crate::pda::state::find_state_pda`]).
///
/// Wire format: `[discriminator=33]`, 1 byte. Required accounts:
/// `[authority (S), rent_recipient (W), state_pda (R), delegate_pda (W),
/// delegate (R)]`.
#[derive(Clone, Debug)]
pub struct RemoveDelegate {
    pub program_id: Pubkey,
    pub authority: Pubkey,
    pub rent_recipient: Pubkey,
    pub state_pda: Pubkey,
    pub delegate_pda: Pubkey,
    pub delegate: Pubkey,
}

impl From<RemoveDelegate> for Instruction {
    fn from(builder: RemoveDelegate) -> Self {
        Instruction {
            program_id: builder.program_id,
            accounts: vec![
                AccountMeta::new_readonly(builder.authority, true),
                AccountMeta::new(builder.rent_recipient, false),
                AccountMeta::new_readonly(builder.state_pda, false),
                AccountMeta::new(builder.delegate_pda, false),
                AccountMeta::new_readonly(builder.delegate, false),
            ],
            data: vec![SolverAuthorityInstruction::RemoveDelegate.discriminator()],
        }
    }
}

/// Parsed inputs of a `RemoveDelegate` instruction.
pub struct RemoveDelegateInput<'a, A> {
    pub authority: &'a A,
    pub rent_recipient: &'a A,
    pub state_pda: &'a A,
    pub delegate_pda: &'a A,
    pub delegate: &'a A,
}

impl<'a, A> InstructionInputParsing<'a, A> for RemoveDelegateInput<'a, A> {
    const DISCRIMINATOR: SolverAuthorityInstruction = SolverAuthorityInstruction::RemoveDelegate;

    fn parse_body(instruction_data: &'a [u8], accounts: &'a [A]) -> Result<Self, ProgramError> {
        if !instruction_data.is_empty() {
            return Err(ProgramError::InvalidInstructionData);
        }

        // Accounts: [authority (S), rent_recipient (W), state_pda (R),
        // delegate_pda (W), delegate (R)].
        let [authority, rent_recipient, state_pda, delegate_pda, delegate, ..] = accounts else {
            return Err(ProgramError::NotEnoughAccountKeys);
        };

        Ok(Self {
            authority,
            rent_recipient,
            state_pda,
            delegate_pda,
            delegate,
        })
    }
}

/// Test scaffolding for `RemoveDelegate` parsing and handling, shared by this
/// crate's tests and the program's via the `test-fixtures` feature.
#[cfg(any(test, feature = "test-fixtures"))]
pub mod fixtures {
    use super::{Instruction, Pubkey, RemoveDelegate};

    /// Number of accounts `RemoveDelegate` expects: authority, rent recipient,
    /// state PDA, delegate PDA, delegate.
    pub const NUM_ACCOUNTS: usize = 5;

    /// `RemoveDelegate` instruction data.
    pub fn remove_delegate_data() -> Vec<u8> {
        let zero = Pubkey::new_from_array([0; 32]);
        Instruction::from(RemoveDelegate {
            program_id: zero,
            authority: zero,
            rent_recipient: zero,
            state_pda: zero,
            delegate_pda: zero,
            delegate: zero,
        })
        .data
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::{remove_delegate_data, NUM_ACCOUNTS};
    use super::*;
    use solana_account_view::AccountView;
    use test_fixtures::account_meta::{
        assert_readonly_nonsigner, assert_readonly_signer, assert_writable_nonsigner,
    };
    use test_fixtures::account_view::{fake_account, fake_sequential_accounts};
    use test_fixtures::key::pubkey_from_seed;

    #[test]
    fn remove_delegate_input_parses_valid_input() {
        let authority = fake_account(pubkey_from_seed("authority"));
        let rent_recipient = fake_account(pubkey_from_seed("rent recipient"));
        let state_pda = fake_account(pubkey_from_seed("state pda"));
        let delegate_pda = fake_account(pubkey_from_seed("delegate pda"));
        let delegate = fake_account(pubkey_from_seed("delegate"));
        let accounts = [authority, rent_recipient, state_pda, delegate_pda, delegate];
        let data = remove_delegate_data();

        let RemoveDelegateInput {
            authority: parsed_authority,
            rent_recipient: parsed_rent_recipient,
            state_pda: parsed_state_pda,
            delegate_pda: parsed_delegate_pda,
            delegate: parsed_delegate,
        } = RemoveDelegateInput::parse(&data, &accounts).expect("parse should succeed");

        assert_eq!(parsed_authority.address(), authority.address());
        assert_eq!(parsed_rent_recipient.address(), rent_recipient.address());
        assert_eq!(parsed_state_pda.address(), state_pda.address());
        assert_eq!(parsed_delegate_pda.address(), delegate_pda.address());
        assert_eq!(parsed_delegate.address(), delegate.address());
    }

    #[test]
    fn remove_delegate_input_rejects_long_data() {
        let mut data = remove_delegate_data();
        data.push(0);
        let accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        assert_eq!(
            RemoveDelegateInput::parse(&data, &accounts).err(),
            Some(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn remove_delegate_input_rejects_missing_accounts() {
        let data = remove_delegate_data();
        let mut accounts: Vec<AccountView> = fake_sequential_accounts::<NUM_ACCOUNTS>().into();
        accounts.pop();
        assert_eq!(
            RemoveDelegateInput::parse(&data, &accounts).err(),
            Some(ProgramError::NotEnoughAccountKeys),
        );
    }

    #[test]
    fn instruction_data_regression() {
        assert_eq!(
            remove_delegate_data(),
            [
                // discriminator (RemoveDelegate = 33)
                0x21,
            ]
        );
    }

    #[test]
    fn instruction_has_expected_accounts() {
        let authority = pubkey_from_seed("authority");
        let rent_recipient = pubkey_from_seed("rent recipient");
        let state_pda = pubkey_from_seed("state pda");
        let delegate_pda = pubkey_from_seed("delegate pda");
        let delegate = pubkey_from_seed("delegate");

        let Instruction { accounts, .. } = RemoveDelegate {
            program_id: pubkey_from_seed("program id"),
            authority,
            rent_recipient,
            state_pda,
            delegate_pda,
            delegate,
        }
        .into();

        assert_eq!(accounts.len(), 5);
        // The authority only signs; the state PDA and the delegate are only
        // read; the delegate PDA is closed and its lamports credited to the
        // rent recipient.
        assert_readonly_signer(&accounts[0], authority);
        assert_writable_nonsigner(&accounts[1], rent_recipient);
        assert_readonly_nonsigner(&accounts[2], state_pda);
        assert_writable_nonsigner(&accounts[3], delegate_pda);
        assert_readonly_nonsigner(&accounts[4], delegate);
    }
}
