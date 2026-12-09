//! State-PDA validation, signing, and solver authentication shared across
//! instruction handlers.

use pinocchio::{
    cpi::{Seed, Signer},
    error::ProgramError,
    AccountView, ProgramResult,
};

use cow_settlement_interface::{data::state::StateAccount, Role, SettlementError};

use crate::pda::state::{validate_is_state_pda, STATE_PDA_SIGNER_SEEDS};

/// Run `f` with a signer for the state PDA
pub fn with_state_pda_signer(f: impl FnOnce(&Signer) -> ProgramResult) -> ProgramResult {
    let signer_seeds = STATE_PDA_SIGNER_SEEDS.map(Seed::from);
    f(&Signer::from(&signer_seeds))
}

/// Checks that `signer` is the settlement-owned-order authority recorded in
/// `state_pda`, which must be the canonical state PDA.
#[inline(always)]
pub fn check_settlement_owned_order_authority(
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

/// Confirm that `solver_account` signed the transaction and is in the solver
/// list held by `state_pda_account`.
///
/// Confirming the state account sits at the canonical state PDA is left to the
/// caller.
#[must_use = "ignoring the result skips solver authentication"]
pub fn require_solver(
    state_pda_account: &AccountView,
    solver_account: &AccountView,
) -> ProgramResult {
    let state = StateAccount::attach(state_pda_account.try_borrow()?)?;
    if !solver_account.is_signer() || !state.is_solver(solver_account.address()) {
        return Err(SettlementError::UnauthorizedSolver.into());
    }
    Ok(())
}
