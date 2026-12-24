use anyhow::Context as _;
use clap::Args as ClapArgs;
use cow_solver_authority_client::cow_solver_authority_interface;
use cow_solver_authority_client::pda::state::DecodedStateAccount;
use solana_pubkey::Pubkey;

use super::role_holder::solver_authority_program;
use crate::cmd::Context;
use crate::utils::output::print_summary;

#[derive(ClapArgs)]
pub struct ShowArgs {
    /// The solver authority program (defaults to the one holding the
    /// settlement program's solver authority role)
    #[arg(long)]
    program: Option<Pubkey>,
}

pub fn run(ctx: Context, args: ShowArgs) -> anyhow::Result<()> {
    let program = solver_authority_program(&ctx.rpc, &ctx.program_id, args.program)?;
    let state_pda = cow_solver_authority_interface::pda::state::find_state_pda(&program).0;
    let data = ctx
        .rpc
        .get_account_data(&state_pda)
        .with_context(|| format!("failed to fetch state account {state_pda}"))?;
    let state = DecodedStateAccount::try_from(data.as_slice())
        .map_err(|e| anyhow::anyhow!("failed to decode state account {state_pda}: {e:?}"))?;

    print_summary(&[
        ("solverAuthorityProgram", &program),
        ("authority", &state.authority),
        ("statePda", &state_pda),
    ]);

    Ok(())
}
