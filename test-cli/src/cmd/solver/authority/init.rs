use anyhow::Context as _;
use clap::Args as ClapArgs;
use cow_solver_authority_client::cow_solver_authority_interface;
use cow_solver_authority_client::instruction::Initialize;
use solana_pubkey::Pubkey;

use crate::cmd::Context;
use crate::utils::output::print_summary;

#[derive(ClapArgs)]
pub struct InitArgs {
    /// The solver authority program to initialize
    #[arg(long)]
    program: Pubkey,

    /// Account authorized to manage the program's delegates (defaults to the
    /// payer)
    #[arg(long)]
    authority: Option<Pubkey>,
}

pub fn run(ctx: Context, args: InitArgs) -> anyhow::Result<()> {
    let payer = ctx.payer();
    let state_pda = cow_solver_authority_interface::pda::state::find_state_pda(&args.program).0;

    let is_initialized = ctx
        .rpc
        .get_account_with_commitment(&state_pda, ctx.rpc.commitment())
        .with_context(|| format!("failed to fetch state account {state_pda}"))?
        .value
        .is_some_and(|account| account.owner == args.program);
    if is_initialized {
        print_summary(&[("statePda", &state_pda), ("status", &"already initialized")]);
        return Ok(());
    }

    let authority = args.authority.unwrap_or(payer);
    let ix = Initialize {
        program_id: args.program,
        payer,
        authority,
    };

    let submission = ctx.submit(&[ix.into()], &[])?;

    print_summary(&submission.summary(&[
        ("solverAuthorityProgram", &args.program),
        ("authority", &authority),
        ("statePda", &state_pda),
    ]));

    Ok(())
}
