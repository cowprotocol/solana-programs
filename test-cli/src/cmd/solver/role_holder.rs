//! Finding the solver authority program that holds the settlement program's
//! solver authority role.

use anyhow::Context as _;
use cow_settlement_client::cow_settlement_interface::{data::state::StateAccount, Role};
use cow_solver_authority_client::cow_solver_authority_interface;
use cow_solver_authority_client::pda::state::DecodedStateAccount;
use solana_pubkey::Pubkey;
use solana_rpc_client::rpc_client::RpcClient;

use crate::utils::parsing::KeypairArg;
use crate::utils::pda::find_state_pda;

/// The solver authority program whose state PDA holds the settlement
/// program's solver authority role, or `None` if the role holder is anything
/// else.
fn solver_authority_program_from(
    rpc: &RpcClient,
    settlement_program: &Pubkey,
) -> anyhow::Result<Option<Pubkey>> {
    let settlement_state_pda = find_state_pda(settlement_program);
    let data = rpc
        .get_account_data(&settlement_state_pda)
        .with_context(|| format!("failed to fetch state account {settlement_state_pda}"))?;
    let solver_authority = StateAccount::attach(data.as_slice())
        .map_err(|e| {
            anyhow::anyhow!("failed to decode state account {settlement_state_pda}: {e:?}")
        })?
        .authority(Role::SolverAuthority);

    let Some(account) = rpc
        .get_account_with_commitment(&solver_authority, rpc.commitment())
        .with_context(|| format!("failed to fetch solver authority account {solver_authority}"))?
        .value
    else {
        // An initialized program state PDA is always funded, this case
        // (unfunded holder like a keypair) isn't the qstate PDA.
        return Ok(None);
    };
    let program = account.owner;
    let program_state_pda = cow_solver_authority_interface::pda::state::find_state_pda(&program).0;
    if solver_authority != program_state_pda {
        return Ok(None);
    }
    if DecodedStateAccount::try_from(account.data.as_slice()).is_err() {
        return Ok(None);
    }
    Ok(Some(program))
}

/// Picks who signs a solver add/remove.
///
/// If a solver authority program holds the role, returns that program and
/// `delegate`. Otherwise returns `None` and `solver_authority`. Fails if the
/// keypair for the other case was given.
pub fn solver_list_signer(
    rpc: &RpcClient,
    settlement_program: &Pubkey,
    solver_authority: Option<KeypairArg>,
    delegate: Option<KeypairArg>,
) -> anyhow::Result<(Option<Pubkey>, Option<KeypairArg>)> {
    let program = solver_authority_program_from(rpc, settlement_program)?;
    let signer = match program {
        None => {
            anyhow::ensure!(
                delegate.is_none(),
                "--delegate was given, but the solver authority role isn't held by a solver authority program"
            );
            solver_authority
        }
        Some(program) => {
            anyhow::ensure!(
                solver_authority.is_none(),
                "--solver-authority was given, but the solver authority role is held by the solver authority program {program}, which only a delegate can act through"
            );
            delegate
        }
    };
    Ok((program, signer))
}

/// `program` if given, otherwise the solver authority program holding the
/// settlement program's solver authority role.
pub fn solver_authority_program(
    rpc: &RpcClient,
    settlement_program: &Pubkey,
    program: Option<Pubkey>,
) -> anyhow::Result<Pubkey> {
    if let Some(program) = program {
        return Ok(program);
    }
    solver_authority_program_from(rpc, settlement_program)?.with_context(|| {
        format!(
            "the solver authority role of settlement program {settlement_program} isn't held by a solver authority program, pass one with --program"
        )
    })
}
