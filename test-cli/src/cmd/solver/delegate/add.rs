use clap::{ArgGroup, Args as ClapArgs};
use cow_solver_authority_client::cow_solver_authority_interface::{
    self, data::delegate::Permissions,
};
use cow_solver_authority_client::instruction::AddDelegate;
use solana_pubkey::Pubkey;

use super::role_holder::solver_authority_program;
use crate::cmd::Context;
use crate::utils::output::print_summary;
use crate::utils::parsing::KeypairArg;

#[derive(ClapArgs)]
// A delegate without any permission can't do anything.
#[command(group(ArgGroup::new("permissions").required(true).multiple(true)))]
pub struct AddArgs {
    /// Address of the new delegate
    delegate: Pubkey,

    /// The solver authority program (defaults to the one holding the
    /// settlement program's solver authority role)
    #[arg(long)]
    program: Option<Pubkey>,

    /// Allow the delegate to add solvers
    #[arg(long, group = "permissions")]
    can_add: bool,

    /// Allow the delegate to remove solvers
    #[arg(long, group = "permissions")]
    can_remove: bool,

    /// Path to the keypair of the solver authority program's authority, which
    /// must sign the change (defaults to the payer keypair, which always funds
    /// the delegate PDA's rent)
    #[arg(long)]
    authority: Option<KeypairArg>,
}

pub fn run(ctx: Context, args: AddArgs) -> anyhow::Result<()> {
    let program = solver_authority_program(&ctx.rpc, &ctx.program_id, args.program)?;
    let payer = ctx.payer();
    let authority = ctx.signer_or(args.authority)?;
    let authority_pubkey = authority.pubkey();

    let ix = AddDelegate {
        program_id: program,
        authority: authority_pubkey,
        payer,
        delegate: args.delegate,
        permissions: Permissions {
            can_add: args.can_add,
            can_remove: args.can_remove,
        },
    };

    let submission = ctx.submit(&[ix.into()], &[&authority])?;

    let state_pda = cow_solver_authority_interface::pda::state::find_state_pda(&program).0;
    print_summary(&submission.summary(&[
        ("added delegate", &args.delegate),
        ("canAdd", &args.can_add),
        ("canRemove", &args.can_remove),
        ("solverAuthorityProgram", &program),
        ("authority", &authority_pubkey),
        ("statePda", &state_pda),
    ]));

    Ok(())
}
