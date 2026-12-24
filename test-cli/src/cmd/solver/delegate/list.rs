use anyhow::Context as _;
use clap::Args as ClapArgs;
use cow_solver_authority_client::pda::delegate::DecodedDelegateAccount;
use solana_pubkey::Pubkey;

use super::role_holder::solver_authority_program;
use crate::cmd::Context;
use crate::utils::output::list_address;

#[derive(ClapArgs)]
pub struct ListArgs {
    /// The solver authority program (defaults to the one holding the
    /// settlement program's solver authority role)
    #[arg(long)]
    program: Option<Pubkey>,
}

pub fn run(ctx: Context, args: ListArgs) -> anyhow::Result<()> {
    let program = solver_authority_program(&ctx.rpc, &ctx.program_id, args.program)?;
    let accounts = ctx
        .rpc
        .get_program_accounts(&program)
        .with_context(|| format!("failed to fetch the accounts of {program}"))?;
    // Skips everything that isn't a delegate: the state PDA, and zero-filled
    // accounts anyone can assign to the program.
    let mut delegates: Vec<_> = accounts
        .iter()
        .filter_map(|(_, account)| DecodedDelegateAccount::try_from(account.data.as_slice()).ok())
        .collect();
    delegates.sort_by_key(|account| account.delegate);

    for DecodedDelegateAccount {
        delegate,
        permissions,
    } in delegates
    {
        let permissions = [
            permissions.can_add.then_some("add"),
            permissions.can_remove.then_some("remove"),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(",");
        println!("{} {permissions}", list_address(&delegate));
    }

    Ok(())
}
