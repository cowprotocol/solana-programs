use clap::Args as ClapArgs;
use cow_settlement_client::instruction::RemoveSolver;
use cow_solver_authority_client::instruction::RemoveSolver as RemoveSolverThroughProgram;
use solana_instruction::Instruction;
use solana_pubkey::Pubkey;

use super::role_holder::solver_list_signer;
use crate::cmd::Context;
use crate::utils::output::print_summary;
use crate::utils::parsing::KeypairArg;
use crate::utils::pda::find_state_pda;

#[derive(ClapArgs)]
pub struct RemoveArgs {
    /// Address of the solver to revoke
    solver: Pubkey,

    /// Path to the solver-authority keypair, which authorizes the change and
    /// must sign it (defaults to the payer keypair). Only when the role isn't
    /// held by a solver authority program.
    #[arg(long, conflicts_with = "delegate")]
    solver_authority: Option<KeypairArg>,

    /// Path to the keypair of a delegate allowed to remove solvers, which must
    /// sign the change (defaults to the payer keypair). Only when the role is
    /// held by a solver authority program.
    #[arg(long)]
    delegate: Option<KeypairArg>,

    /// Account that receives the rent freed by removing the solver (defaults to
    /// the payer)
    #[arg(long)]
    rent_recipient: Option<Pubkey>,
}

pub fn run(ctx: Context, args: RemoveArgs) -> anyhow::Result<()> {
    let payer = ctx.payer();
    let (program, signer) = solver_list_signer(
        &ctx.rpc,
        &ctx.program_id,
        args.solver_authority,
        args.delegate,
    )?;
    let signer = ctx.signer_or(signer)?;
    let signer_pubkey = signer.pubkey();
    let rent_recipient = args.rent_recipient.unwrap_or(payer);

    let ix: Instruction = match program {
        None => RemoveSolver {
            program_id: ctx.program_id,
            authority: signer_pubkey,
            rent_recipient,
            solver: args.solver,
        }
        .into(),
        Some(program) => RemoveSolverThroughProgram {
            program_id: program,
            settlement_program: ctx.program_id,
            delegate: signer_pubkey,
            rent_recipient,
            solver: args.solver,
        }
        .into(),
    };

    let submission = ctx.submit(&[ix], &[&signer])?;

    let state_pda = find_state_pda(&ctx.program_id);
    let mut rows: Vec<(&str, &dyn ToString)> = vec![("removed solver", &args.solver)];
    match &program {
        None => rows.push(("solverAuthority", &signer_pubkey)),
        Some(program) => rows.extend([
            ("solverAuthorityProgram", program as &dyn ToString),
            ("delegate", &signer_pubkey),
        ]),
    }
    rows.push(("rentRecipient", &rent_recipient));
    rows.push(("statePda", &state_pda));
    print_summary(&submission.summary(&rows));

    Ok(())
}
