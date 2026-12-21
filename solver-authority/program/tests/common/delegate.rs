//! Helpers for tests involving delegates.

use cow_solver_authority_client::instruction::AddDelegate;
use cow_solver_authority_interface::data::delegate::Permissions;
use litesvm::LiteSVM;
use solana_sdk::{
    pubkey::Pubkey,
    signature::Signer,
    transaction::{Transaction, TransactionError},
};

use test_svm::util::transaction::signed_tx;

use super::InitializedParams;

/// Delegate permissions granting only `can_add`.
pub const ADD_ONLY: Permissions = Permissions {
    can_add: true,
    can_remove: false,
};

/// A transaction in which the authority adds `delegate` with `permissions`,
/// with the test payer funding it.
pub fn add_delegate_tx(
    svm: &LiteSVM,
    params: &InitializedParams,
    delegate: &Pubkey,
    permissions: Permissions,
) -> Transaction {
    let ix = AddDelegate {
        program_id: params.program_id,
        authority: params.authority.pubkey(),
        payer: params.payer.pubkey(),
        delegate: *delegate,
        permissions,
    };
    signed_tx(svm, &params.payer, &[&params.authority], [ix])
}

/// Send [`add_delegate_tx`].
pub fn add_delegate(
    svm: &mut LiteSVM,
    params: &InitializedParams,
    delegate: &Pubkey,
    permissions: Permissions,
) -> Result<(), TransactionError> {
    let tx = add_delegate_tx(svm, params, delegate, permissions);
    svm.send_transaction(tx)
        .map(|_| ())
        .map_err(|meta| meta.err)
}
