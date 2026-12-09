//! `CreateOrder` instruction handler.

use cow_settlement_interface::{
    data::{
        intent::{extract_owner, EncodedOrderIntent},
        order::{self, OrderAccount},
        state::StateAccount,
    },
    instruction::{create_order::CreateOrderInput, InstructionInputParsing},
    pda::order::order_pda_seeds,
    Role, SettlementError,
};
use pinocchio::{error::ProgramError, AccountView, Address, ProgramResult};

use crate::pda::state::{validate_is_state_pda, STATE_PDA};
use crate::processor::utils::{intent::OrderIntentAccessor, pda::CanonicalPda};

pub fn process_create_order(
    program_id: &Address,
    accounts: &mut [AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    let CreateOrderInput {
        intent_bytes,
        owner,
        created_by,
        order_pda,
        state_pda,
    } = CreateOrderInput::parse(instruction_data, accounts)?;

    // The order is authenticated by its owner's signature, or by the
    // settlement-owned-order authority's for an order owned by the state PDA,
    // which has no key to sign with.
    if !owner.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }
    // `process_new_onchain_order` validates the intent; only its owner is
    // needed beforehand, to pick who authorizes the creation.
    let expected_owner = if extract_owner(&intent_bytes) == STATE_PDA.as_array() {
        check_settlement_owned_order_authority(owner, state_pda)?;
        &STATE_PDA
    } else {
        owner.address()
    };

    process_new_onchain_order(
        program_id,
        (order_pda, &intent_bytes),
        expected_owner,
        created_by,
        false,
    )
}

/// Checks that `signer` is the settlement-owned-order authority recorded in
/// `state_pda`, which must be the canonical state PDA.
#[inline(always)]
pub(crate) fn check_settlement_owned_order_authority(
    signer: &AccountView,
    state_pda: Option<&AccountView>,
) -> ProgramResult {
    let state_pda = state_pda.ok_or(ProgramError::NotEnoughAccountKeys)?;
    validate_is_state_pda(state_pda.address().as_array())?;
    let authority =
        StateAccount::from_account(state_pda)?.authority(Role::SettlementOwnedOrderAuthority);
    if signer.address() != &authority {
        return Err(SettlementError::UnauthorizedSettlementOwnedOrder.into());
    }
    Ok(())
}

/// Create a new on-chain order PDA at the specified address, with the given
/// encoded intent data, owned by the expected order, and flagged as created by
/// the specified address. `cancelled` is the order's initial state: `false` for
/// a normal creation, `true` when the order is created already cancelled.
///
/// This function performs all necessary validity checks and reverts if the
/// order has already been created before.
pub(crate) fn process_new_onchain_order(
    program_id: &Address,
    (order_pda, intent_bytes): (&AccountView, &[u8; EncodedOrderIntent::SIZE]),
    expected_owner: &Address,
    created_by: &AccountView,
    cancelled: bool,
) -> ProgramResult {
    let intent = OrderIntentAccessor::attach(intent_bytes)?;
    let intent_uid = intent.uid();

    if expected_owner.as_array() != intent.owner() {
        return Err(SettlementError::OwnerMismatch.into());
    }

    let bump = CanonicalPda {
        program_id,
        payer: created_by,
        pda: order_pda,
        size: order::SIZE as u64,
        owner: program_id,
        seeds: order_pda_seeds(&intent_uid),
    }
    .create_new()?;

    // A copied `AccountView` handle writes through to the same runtime account.
    let mut order_pda = *order_pda;
    OrderAccount::initialize(
        order_pda.try_borrow_mut()?,
        bump,
        cancelled,
        0,
        0,
        created_by.address(),
        intent_bytes,
    )?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::pda::ID as PROGRAM_ID;
    use cow_settlement_interface::data::intent::fixtures::{BUY_AMOUNT_OFFSET, SELL_AMOUNT_OFFSET};
    use cow_settlement_interface::data::intent::{Flags, OrderIntent, OrderKind};
    use cow_settlement_interface::instruction::create_order::fixtures::{
        default_order_data, valid_intent_bytes, NUM_ACCOUNTS,
    };
    use cow_settlement_interface::instruction::fixtures::{
        fake_account, fake_account_from, fake_sequential_accounts,
    };

    use pinocchio::account::RuntimeAccount;

    use super::*;

    #[test]
    fn process_create_order_propagates_parse_error() {
        let intent_bytes = valid_intent_bytes();
        let mut data = default_order_data(&intent_bytes);
        // We generate a parse error by having less bytes than necessary.
        data.pop();
        let mut accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();

        assert_eq!(
            process_create_order(&PROGRAM_ID, &mut accounts, &data),
            Err(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn process_create_order_rejects_invalid_encoded_intent() {
        let valid_bytes = valid_intent_bytes();
        let intent = OrderIntent::try_from(&valid_bytes).expect("should be valid");
        let intent_bytes_buy = EncodedOrderIntent::from(&OrderIntent {
            flags: Flags {
                kind: OrderKind::Buy,
                ..intent.flags
            },
            ..intent.clone()
        });
        let intent_bytes_sell = EncodedOrderIntent::from(&OrderIntent {
            flags: Flags {
                kind: OrderKind::Sell,
                ..intent.flags
            },
            ..intent
        });
        fn first_differing_byte(lhs: &[u8], rhs: &[u8]) -> Option<usize> {
            lhs.iter().zip(rhs).position(|(l, r)| l != r)
        }
        let kind_offset =
            first_differing_byte(intent_bytes_buy.as_slice(), intent_bytes_sell.as_slice())
                .expect("kind is different");

        let mut intent_bytes: [u8; EncodedOrderIntent::SIZE] = (&intent_bytes_buy).into();
        // Invalid order kind
        intent_bytes[kind_offset] = 0x42;

        let data = default_order_data(&intent_bytes);
        let mut accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        // The owner must sign for the handler to reach intent validation; the
        // intent bytes are what's invalid here.
        accounts[0] = fake_account_from(RuntimeAccount {
            is_signer: 1,
            ..Default::default()
        });

        assert_eq!(
            process_create_order(&PROGRAM_ID, &mut accounts, &data),
            Err(ProgramError::InvalidInstructionData),
        );
    }

    #[test]
    fn process_create_order_rejects_nonsigner_owner() {
        let intent_bytes = valid_intent_bytes();
        let data = default_order_data(&intent_bytes);
        let intent: OrderIntent = (&intent_bytes).try_into().expect("should be valid");
        let owner_account = fake_account(intent.owner);

        // Test setup: owner is not a signer.
        assert!(!owner_account.is_signer());

        let mut accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        accounts[0] = owner_account;

        assert_eq!(
            process_create_order(&PROGRAM_ID, &mut accounts, &data),
            Err(ProgramError::MissingRequiredSignature),
        );
    }

    #[test]
    fn process_create_order_rejects_owner_mismatch() {
        let intent_bytes = valid_intent_bytes();
        let data = default_order_data(&intent_bytes);
        let intent: OrderIntent = (&intent_bytes).try_into().expect("should be valid");
        let owner_runtime_account = RuntimeAccount {
            address: Address::new_from_array([0x67; 32]),
            is_signer: 1,
            ..Default::default()
        };

        // Test setup: owner doesn't match.
        assert_ne!(owner_runtime_account.address, intent.owner);

        let mut accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
        accounts[0] = fake_account_from(owner_runtime_account);

        assert_eq!(
            process_create_order(&PROGRAM_ID, &mut accounts, &data),
            Err(SettlementError::OwnerMismatch.into()),
        );
    }
    #[test]
    fn process_create_order_rejects_zero_amount() {
        // A zero amount can't be built through the NonZeroU64-typed
        // OrderIntent, so we build the wire bytes directly: a valid intent with
        // one amount slot zeroed.
        for offset in [SELL_AMOUNT_OFFSET, BUY_AMOUNT_OFFSET] {
            let mut intent_bytes = valid_intent_bytes();
            intent_bytes[offset..offset + 8].fill(0);
            let data = default_order_data(&intent_bytes);

            let mut accounts = fake_sequential_accounts::<NUM_ACCOUNTS>();
            accounts[0] = fake_account_from(RuntimeAccount {
                is_signer: 1,
                ..Default::default()
            });

            assert_eq!(
                process_create_order(&PROGRAM_ID, &mut accounts, &data),
                Err(SettlementError::ZeroOrderAmount.into()),
            );
        }
    }

    /// Orders owned by the state PDA, created by the settlement-owned-order
    /// authority.
    mod settlement_owned {
        use crate::pda::state::STATE_PDA;
        use cow_settlement_interface::data::intent::fixtures::sample_intent;
        use cow_settlement_interface::data::state::fixtures::state_account_bytes;
        use cow_settlement_interface::data::state::StateInitArgs;
        use cow_settlement_interface::fixtures::pubkey_from_seed;
        use cow_settlement_interface::instruction::create_order::SYSTEM_PROGRAM_ID;
        use cow_settlement_interface::instruction::fixtures::{
            fake_account_with_data, fake_signer,
        };
        use cow_settlement_interface::Pubkey;
        use std::sync::LazyLock;

        use super::*;

        // Positions within [`base_accounts`].
        const OWNER: usize = 0;
        const STATE: usize = 4;

        static SETTLEMENT_OWNED_ORDER_AUTHORITY: LazyLock<Address> =
            LazyLock::new(|| pubkey_from_seed("settlement-owned-order authority"));

        /// The [`StateInitArgs`] planted by [`base_accounts`].
        fn base_init_args() -> StateInitArgs {
            StateInitArgs {
                manager: pubkey_from_seed("base_init_args's unused manager"),
                solver_authority: pubkey_from_seed("base_init_args's unused solver authority"),
                reclaim_authority: pubkey_from_seed("base_init_args's unused reclaim authority"),
                settlement_owned_order_authority: *SETTLEMENT_OWNED_ORDER_AUTHORITY,
            }
        }

        /// Instruction data for an order owned by `owner`; the other fields
        /// come from [`sample_intent`].
        fn intent_data(owner: Pubkey) -> Vec<u8> {
            let intent = OrderIntent {
                owner,
                ..sample_intent(Default::default())
            };
            default_order_data(&(&EncodedOrderIntent::from(&intent)).into())
        }

        /// Accounts for a settlement-owned order signed by
        /// [`SETTLEMENT_OWNED_ORDER_AUTHORITY`], each one well-formed. The
        /// order PDA is only a placeholder: every test here stops before the
        /// (CPI-based) allocation, so its address doesn't matter.
        fn base_accounts() -> [AccountView; NUM_ACCOUNTS + 1] {
            [
                fake_signer(*SETTLEMENT_OWNED_ORDER_AUTHORITY),
                fake_signer(pubkey_from_seed("base_accounts's created_by")),
                fake_account(pubkey_from_seed("base_accounts's order pda")),
                fake_account(SYSTEM_PROGRAM_ID),
                fake_account_with_data(STATE_PDA, &state_account_bytes(&base_init_args(), &[])),
            ]
        }

        #[test]
        fn sanity_check_accounts_at_expected_positions() {
            let accounts = base_accounts();
            assert_eq!(
                *accounts[OWNER].address(),
                *SETTLEMENT_OWNED_ORDER_AUTHORITY,
                "the OWNER variable doesn't point to the settlement-owned-order authority"
            );
            assert_eq!(
                *accounts[STATE].address(),
                STATE_PDA,
                "the STATE variable doesn't point to the state PDA"
            );
        }

        #[test]
        fn rejects_missing_state_pda() {
            let mut accounts = base_accounts();
            assert_eq!(
                process_create_order(&PROGRAM_ID, &mut accounts[..STATE], &intent_data(STATE_PDA)),
                Err(ProgramError::NotEnoughAccountKeys),
            );
        }

        #[test]
        fn rejects_non_canonical_state_pda() {
            let mut accounts = base_accounts();
            accounts[STATE] = fake_account_with_data(
                pubkey_from_seed("not the state pda"),
                &state_account_bytes(&base_init_args(), &[]),
            );
            assert_eq!(
                process_create_order(&PROGRAM_ID, &mut accounts, &intent_data(STATE_PDA)),
                Err(SettlementError::StateAccountMismatch.into()),
            );
        }

        #[test]
        fn rejects_wrong_authority() {
            let mut accounts = base_accounts();
            accounts[OWNER] = fake_signer(pubkey_from_seed("unrelated"));
            assert_eq!(
                process_create_order(&PROGRAM_ID, &mut accounts, &intent_data(STATE_PDA)),
                Err(SettlementError::UnauthorizedSettlementOwnedOrder.into()),
            );
        }

        #[test]
        fn rejects_nonsigner_authority() {
            let mut accounts = base_accounts();
            // `fake_account`, unlike `fake_signer`, leaves the signer flag clear.
            accounts[OWNER] = fake_account(*SETTLEMENT_OWNED_ORDER_AUTHORITY);
            assert_eq!(
                process_create_order(&PROGRAM_ID, &mut accounts, &intent_data(STATE_PDA)),
                Err(ProgramError::MissingRequiredSignature),
            );
        }

        #[test]
        fn authority_cannot_create_an_order_for_another_owner() {
            let mut accounts = base_accounts();
            let data = intent_data(pubkey_from_seed("unrelated owner"));
            assert_eq!(
                process_create_order(&PROGRAM_ID, &mut accounts, &data),
                Err(SettlementError::OwnerMismatch.into()),
            );
        }
    }
}
