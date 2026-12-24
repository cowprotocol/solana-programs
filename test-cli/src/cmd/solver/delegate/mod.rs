use clap::{Parser, Subcommand};

use super::role_holder;
use crate::cmd::Context;

mod add;
mod list;
mod remove;

use add::AddArgs;
use list::ListArgs;
use remove::RemoveArgs;

#[derive(Parser)]
pub struct DelegateArgs {
    #[command(subcommand)]
    command: DelegateCommand,
}

#[derive(Subcommand)]
enum DelegateCommand {
    #[command(
        about = "Allow an account to add and/or remove solvers through a solver authority program"
    )]
    Add(AddArgs),
    #[command(about = "Revoke a delegate of a solver authority program")]
    Remove(RemoveArgs),
    #[command(about = "List the delegates of a solver authority program and their permissions")]
    List(ListArgs),
}

pub fn run(ctx: Context, args: DelegateArgs) -> anyhow::Result<()> {
    match args.command {
        DelegateCommand::Add(args) => add::run(ctx, args),
        DelegateCommand::Remove(args) => remove::run(ctx, args),
        DelegateCommand::List(args) => list::run(ctx, args),
    }
}
