use clap::{Parser, Subcommand};

use super::role_holder;
use crate::cmd::Context;

mod init;
mod show;
mod transfer;

use init::InitArgs;
use show::ShowArgs;
use transfer::TransferArgs;

#[derive(Parser)]
pub struct AuthorityArgs {
    #[command(subcommand)]
    command: AuthorityCommand,
}

#[derive(Subcommand)]
enum AuthorityCommand {
    #[command(about = "Create the state PDA of a solver authority program, setting its authority")]
    Init(InitArgs),
    #[command(about = "Hand a solver authority program's authority to a new account")]
    Transfer(TransferArgs),
    #[command(about = "Show the authority and state PDA of a solver authority program")]
    Show(ShowArgs),
}

pub fn run(ctx: Context, args: AuthorityArgs) -> anyhow::Result<()> {
    match args.command {
        AuthorityCommand::Init(args) => init::run(ctx, args),
        AuthorityCommand::Transfer(args) => transfer::run(ctx, args),
        AuthorityCommand::Show(args) => show::run(ctx, args),
    }
}
