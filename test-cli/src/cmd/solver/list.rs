use anyhow::Context as _;

use cow_settlement_client::cow_settlement_interface::data::state::StateAccount;

use crate::cmd::Context;
use crate::utils::output::list_address;
use crate::utils::pda::find_state_pda;

pub fn run(ctx: Context) -> anyhow::Result<()> {
    let state_pda = find_state_pda(&ctx.program_id);
    let data = ctx
        .rpc
        .get_account_data(&state_pda)
        .with_context(|| format!("failed to fetch state account {state_pda}"))?;
    let state = StateAccount::attach(data.as_slice())
        .map_err(|e| anyhow::anyhow!("failed to decode state account {state_pda}: {e:?}"))?;

    for solver in state.solvers() {
        println!("{}", list_address(&solver));
    }

    Ok(())
}
