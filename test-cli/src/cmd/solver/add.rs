use clap::Args as ClapArgs;
use cow_settlement_client::instruction::AddSolver;
use cow_solver_authority_client::instruction::AddSolver as AddSolverThroughProgram;
use solana_instruction::Instruction;
use solana_pubkey::Pubkey;

use super::role_holder::solver_list_signer;
use crate::cmd::Context;
use crate::utils::output::print_summary;
use crate::utils::parsing::KeypairArg;
use crate::utils::pda::find_state_pda;

#[derive(ClapArgs)]
pub struct AddArgs {
    /// Address of the solver to authorize
    solver: Pubkey,

    /// Path to the solver-authority keypair, which authorizes the change and
    /// must sign it (defaults to the payer keypair, which always funds the
    /// state PDA's growth). Only when the role isn't held by a solver
    /// authority program.
    #[arg(long, conflicts_with = "delegate")]
    solver_authority: Option<KeypairArg>,

    /// Path to the keypair of a delegate allowed to add solvers, which must
    /// sign the change (defaults to the payer keypair). Only when the role is
    /// held by a solver authority program.
    #[arg(long)]
    delegate: Option<KeypairArg>,
}

pub fn run(ctx: Context, args: AddArgs) -> anyhow::Result<()> {
    let payer = ctx.payer();
    let (program, signer) = solver_list_signer(
        &ctx.rpc,
        &ctx.program_id,
        args.solver_authority,
        args.delegate,
    )?;
    let signer = ctx.signer_or(signer)?;
    let signer_pubkey = signer.pubkey();

    let ix: Instruction = match program {
        None => AddSolver {
            program_id: ctx.program_id,
            authority: signer_pubkey,
            payer,
            solver: args.solver,
        }
        .into(),
        Some(program) => AddSolverThroughProgram {
            program_id: program,
            settlement_program: ctx.program_id,
            delegate: signer_pubkey,
            payer,
            solver: args.solver,
        }
        .into(),
    };

    let submission = ctx.submit(&[ix], &[&signer])?;

    let state_pda = find_state_pda(&ctx.program_id);
    let mut rows: Vec<(&str, &dyn ToString)> = vec![("added solver", &args.solver)];
    match &program {
        None => rows.push(("solverAuthority", &signer_pubkey)),
        Some(program) => rows.extend([
            ("solverAuthorityProgram", program as &dyn ToString),
            ("delegate", &signer_pubkey),
        ]),
    }
    rows.push(("statePda", &state_pda));
    print_summary(&submission.summary(&rows));

    Ok(())
}
