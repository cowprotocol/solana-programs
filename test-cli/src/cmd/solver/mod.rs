use clap::{Parser, Subcommand};

use super::Context;

mod add;
mod authority;
mod delegate;
mod list;
mod remove;
mod role_holder;

use add::AddArgs;
use authority::AuthorityArgs;
use delegate::DelegateArgs;
use remove::RemoveArgs;

#[derive(Parser)]
pub struct SolverArgs {
    #[command(subcommand)]
    command: SolverCommand,
}

#[derive(Subcommand)]
enum SolverCommand {
    #[command(about = "Authorize a solver to settle orders")]
    Add(AddArgs),
    #[command(about = "Revoke a solver's authorization to settle orders")]
    Remove(RemoveArgs),
    #[command(about = "List the authorized solvers")]
    List,
    #[command(about = "Manage the delegates of a solver authority program")]
    Delegate(DelegateArgs),
    #[command(about = "Manage the authority of a solver authority program")]
    Authority(AuthorityArgs),
}

pub fn run(ctx: Context, args: SolverArgs) -> anyhow::Result<()> {
    match args.command {
        SolverCommand::Add(args) => add::run(ctx, args),
        SolverCommand::Remove(args) => remove::run(ctx, args),
        SolverCommand::List => list::run(ctx),
        SolverCommand::Delegate(args) => delegate::run(ctx, args),
        SolverCommand::Authority(args) => authority::run(ctx, args),
    }
}
