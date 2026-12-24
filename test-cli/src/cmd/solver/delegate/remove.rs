use clap::Args as ClapArgs;
use cow_solver_authority_client::cow_solver_authority_interface;
use cow_solver_authority_client::instruction::RemoveDelegate;
use solana_pubkey::Pubkey;

use super::role_holder::solver_authority_program;
use crate::cmd::Context;
use crate::utils::output::print_summary;
use crate::utils::parsing::KeypairArg;

#[derive(ClapArgs)]
pub struct RemoveArgs {
    /// Address of the delegate to revoke
    delegate: Pubkey,

    /// The solver authority program (defaults to the one holding the
    /// settlement program's solver authority role)
    #[arg(long)]
    program: Option<Pubkey>,

    /// Path to the keypair of the solver authority program's authority, which
    /// must sign the change (defaults to the payer keypair)
    #[arg(long)]
    authority: Option<KeypairArg>,

    /// Account that receives the rent freed by removing the delegate (defaults
    /// to the payer)
    #[arg(long)]
    rent_recipient: Option<Pubkey>,
}

pub fn run(ctx: Context, args: RemoveArgs) -> anyhow::Result<()> {
    let program = solver_authority_program(&ctx.rpc, &ctx.program_id, args.program)?;
    let payer = ctx.payer();
    let authority = ctx.signer_or(args.authority)?;
    let authority_pubkey = authority.pubkey();
    let rent_recipient = args.rent_recipient.unwrap_or(payer);

    let ix = RemoveDelegate {
        program_id: program,
        authority: authority_pubkey,
        rent_recipient,
        delegate: args.delegate,
    };

    let submission = ctx.submit(&[ix.into()], &[&authority])?;

    let state_pda = cow_solver_authority_interface::pda::state::find_state_pda(&program).0;
    print_summary(&submission.summary(&[
        ("removed delegate", &args.delegate),
        ("solverAuthorityProgram", &program),
        ("authority", &authority_pubkey),
        ("rentRecipient", &rent_recipient),
        ("statePda", &state_pda),
    ]));

    Ok(())
}
