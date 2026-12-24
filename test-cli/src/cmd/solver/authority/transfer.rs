use clap::Args as ClapArgs;
use cow_solver_authority_client::cow_solver_authority_interface;
use cow_solver_authority_client::instruction::TransferAuthority;
use solana_pubkey::Pubkey;

use super::role_holder::solver_authority_program;
use crate::cmd::Context;
use crate::utils::output::print_summary;
use crate::utils::parsing::KeypairArg;

#[derive(ClapArgs)]
pub struct TransferArgs {
    /// Address that becomes the program's new authority
    new_authority: Pubkey,

    /// The solver authority program (defaults to the one holding the
    /// settlement program's solver authority role)
    #[arg(long)]
    program: Option<Pubkey>,

    /// Path to the keypair of the program's current authority, which must sign
    /// the transfer (defaults to the payer keypair)
    #[arg(long)]
    authority: Option<KeypairArg>,
}

pub fn run(ctx: Context, args: TransferArgs) -> anyhow::Result<()> {
    let program = solver_authority_program(&ctx.rpc, &ctx.program_id, args.program)?;
    let authority = ctx.signer_or(args.authority)?;
    let authority_pubkey = authority.pubkey();

    let ix = TransferAuthority {
        program_id: program,
        authority: authority_pubkey,
        new_authority: args.new_authority,
    };

    let submission = ctx.submit(&[ix.into()], &[&authority])?;

    let state_pda = cow_solver_authority_interface::pda::state::find_state_pda(&program).0;
    print_summary(&submission.summary(&[
        ("newAuthority", &args.new_authority),
        ("solverAuthorityProgram", &program),
        ("authority", &authority_pubkey),
        ("statePda", &state_pda),
    ]));

    Ok(())
}
