//! Shared helper for PDA-related tests.

use litesvm::{types::TransactionMetadata, LiteSVM};
use solana_sdk::{
    instruction::InstructionError,
    pubkey::Pubkey,
    transaction::{Transaction, TransactionError},
};
use test_svm::util::{self, transaction::assert_instruction_error};

/// Send the transaction built by `make_tx` twice and assert the account it
/// creates is byte-for-byte unchanged by the second run. The first transaction
/// must succeed; the second is sent and its outcome returned so the caller can
/// assert on it (a no-op success or a revert). The success metadata is returned
/// as-is; only the large failure metadata is reduced to its `TransactionError`.
#[track_caller]
fn recreate_leaving_account_unchanged(
    svm: &mut LiteSVM,
    account: &Pubkey,
    make_tx: impl Fn(&LiteSVM) -> Transaction,
) -> Result<TransactionMetadata, TransactionError> {
    let tx = make_tx(svm);
    svm.send_transaction(tx)
        .expect("first creation should succeed");
    let before = svm
        .get_account(account)
        .expect("account should exist after the first creation");

    // We don't want to send the exact same transaction twice in the same block
    // because Solana doesn't allow it. We force the transactions to be
    // different by expiring the block hash
    svm.expire_blockhash();

    let tx = make_tx(svm);
    // Note: the transaction may be reverting, we don't check that here.
    let result = svm.send_transaction(tx);

    let after = svm
        .get_account(account)
        .expect("account should still exist");
    assert_eq!(
        before, after,
        "the second creation must not modify the account"
    );

    result.map_err(|meta| meta.err)
}

/// Send the transaction built by `make_tx` twice and assert the second run is
/// a no-op for the input account: both transactions succeed and the input
/// account is byte-for-byte unchanged compared to the second.
#[track_caller]
pub fn assert_recreate_is_noop(
    svm: &mut LiteSVM,
    account: &Pubkey,
    make_tx: impl Fn(&LiteSVM) -> Transaction,
) {
    recreate_leaving_account_unchanged(svm, account, make_tx)
        .expect("recreating an existing account should succeed as a no-op");
}

/// Send the transaction built by `make_tx` twice and assert the second run is
/// rejected because the account already exists: the first transaction succeeds,
/// the second reverts with `AccountAlreadyInitialized`, and the account is left
/// byte-for-byte unchanged.
#[track_caller]
pub fn assert_recreate_is_rejected(
    svm: &mut LiteSVM,
    account: &Pubkey,
    make_tx: impl Fn(&LiteSVM) -> Transaction,
) {
    assert_instruction_error(
        recreate_leaving_account_unchanged(svm, account, make_tx),
        InstructionError::AccountAlreadyInitialized,
    );
}

/// Pre-fund `account`'s address, then send the transaction built by `make_tx`
/// and assert creation still succeeds and leaves `account` holding exactly its
/// rent-exempt minimum.
pub fn assert_security_creation_survives_prefund(
    svm: &mut LiteSVM,
    account: &Pubkey,
    make_tx: impl FnOnce(&LiteSVM) -> Transaction,
) {
    // Sanity check: the address must start empty.
    assert!(
        svm.get_account(account).is_none(),
        "account must not already exist before pre-funding"
    );

    // The smallest balance an account can actually hold: the runtime rejects a
    // transfer that would leave the recipient below the rent-exempt minimum, so
    // a griefer can't park a single lamport. Rent exemption for zero data is
    // therefore the cheapest stray balance an attacker can place at the address,
    // and it's below any real PDA's rent, so creation must still top it up.
    let stray_balance = svm.minimum_balance_for_rent_exemption(0);
    svm.airdrop(account, stray_balance)
        .expect("pre-funding the PDA address should succeed");

    let tx = make_tx(svm);
    svm.send_transaction(tx)
        .expect("creation must succeed even when the address is pre-funded");

    let created = svm
        .get_account(account)
        .expect("account should exist after creation");
    util::account::assert_rent_exempt(svm, &created);
}
