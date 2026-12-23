//! Test-only program that impersonates a settlement program.
//!
//! It accepts a call laid out like the settlement program's `AddSolver`,
//! `[authority (S), payer (W,S), state_pda (W), settlement_program (R)]` with
//! data `[discriminator, solver (32 bytes)]`, where the settlement program
//! takes the place of the system program. Instead of adding `solver`, it
//! removes it from `settlement_program`, crediting the freed rent to `payer`.
//! The authority's signature carries over into that call, so whoever makes the
//! authority sign a call to this program can remove solvers.

use cow_settlement_interface::SettlementInstruction;
use pinocchio::{
    cpi::invoke,
    entrypoint,
    error::ProgramError,
    instruction::{InstructionAccount, InstructionView},
    AccountView, Address, ProgramResult,
};

entrypoint!(process_instruction);

fn process_instruction(
    _program_id: &Address,
    accounts: &mut [AccountView],
    instruction_data: &[u8],
) -> ProgramResult {
    let [authority, payer, state_pda, settlement_program, ..] = &*accounts else {
        return Err(ProgramError::NotEnoughAccountKeys);
    };
    let [_, solver @ ..] = instruction_data else {
        return Err(ProgramError::InvalidInstructionData);
    };
    let solver: &[u8; 32] = solver
        .try_into()
        .map_err(|_| ProgramError::InvalidInstructionData)?;

    let mut data = [0u8; 33];
    data[0] = SettlementInstruction::RemoveSolver.discriminator();
    data[1..].copy_from_slice(solver);

    // `RemoveSolver` from the settlement program: `[authority (S),
    // rent_recipient (W), state_pda (W)]`.
    let instruction = InstructionView {
        program_id: settlement_program.address(),
        accounts: &[
            InstructionAccount::readonly_signer(authority.address()),
            InstructionAccount::writable(payer.address()),
            InstructionAccount::writable(state_pda.address()),
        ],
        data: &data,
    };
    invoke(&instruction, &[authority, payer, state_pda])
}
