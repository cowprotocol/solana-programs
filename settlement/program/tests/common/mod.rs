//! Shared scaffolding for the settlement integration tests.

#![allow(
    dead_code,
    reason = "integration tests compile as separate crates, so items only used by a subset of the test binaries look dead to the others"
)]
pub mod active_token;
pub mod benchmark;
pub mod buffer;
pub mod order;
pub mod pda;
pub mod settlement;
pub mod state;
pub mod token;
pub mod token_2022;

#[allow(
    unused_imports,
    reason = "re-exported for the suites that use the macro; the others never name it"
)]
pub(crate) use active_token::also_under_token_2022;

use cow_settlement::pda::state::STATE_PDA;
use cow_settlement_client::instruction::{AddSolver, Initialize};
use cow_settlement_interface::instruction::initialize::INITIALIZER;
use cow_settlement_interface::Instruction;
use litesvm::{types::TransactionMetadata, LiteSVM};
use solana_sdk::{
    message::Message,
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    transaction::{Transaction, TransactionError},
};
use test_utils::util::keys::unique_keypair;

pub const PROGRAM_SO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../target/deploy/cow_settlement.so"
);

/// Spin up a `LiteSVM`, deploy the compiled `settlement.so` under the declared
/// program ID (the only one its pinned state PDA works under), and airdrop a
/// payer keypair.
pub fn setup() -> (LiteSVM, Pubkey, Keypair) {
    let mut svm = LiteSVM::new();
    let program_id = cow_settlement::pda::ID;
    svm.add_program_from_file(program_id, PROGRAM_SO)
        .expect("compiled program .so not found, run `just build-program` first");

    let payer = unique_keypair();
    svm.airdrop(&payer.pubkey(), 1_000_000_000)
        .expect("airdrop to payer should succeed");
    svm.airdrop(&INITIALIZER, 1_000_000_000)
        .expect("airdrop to initializer should succeed");

    (svm, program_id, payer)
}

/// A settlement initialized by [`setup_init`], with all authorities held as
/// keypairs the test can sign transfers with.
pub struct InitializedParams {
    pub program_id: Pubkey,
    pub payer: Keypair,
    pub state_pda: Pubkey,
    pub manager: Keypair,
    pub solver_authority: Keypair,
    pub reclaim: Keypair,
    pub settlement_owned_order: Keypair,
}

/// [`setup`] followed by a successful `Initialize` whose authorities are
/// keypairs the test controls, so it can sign on their behalf.
///
/// Returns the SVM and an [`InitializedParams`] bundling the program id, the
/// fee payer, the state PDA, and all authority keypairs.
pub fn setup_init() -> (LiteSVM, InitializedParams) {
    let (mut svm, program_id, payer) = setup();
    let manager = unique_keypair();
    let solver_authority = unique_keypair();
    let reclaim = unique_keypair();
    let settlement_owned_order = unique_keypair();
    svm = state::initialize(
        svm,
        Initialize {
            program_id,
            payer: INITIALIZER,
            manager: manager.pubkey(),
            solver_authority: solver_authority.pubkey(),
            reclaim_authority: reclaim.pubkey(),
            settlement_owned_order_authority: settlement_owned_order.pubkey(),
        },
    );

    (
        svm,
        InitializedParams {
            program_id,
            payer,
            state_pda: STATE_PDA,
            manager,
            solver_authority,
            reclaim,
            settlement_owned_order,
        },
    )
}

/// Register `solver` in the state PDA's solver list, authorized by the solver
/// authority and paid by the fee payer.
pub fn register_solver(svm: &mut LiteSVM, params: &InitializedParams, solver: &Pubkey) {
    let tx = Transaction::new_signed_with_payer(
        &[AddSolver {
            program_id: params.program_id,
            authority: params.solver_authority.pubkey(),
            payer: params.payer.pubkey(),
            solver: *solver,
        }
        .into()],
        Some(&params.payer.pubkey()),
        &[&params.payer, &params.solver_authority],
        svm.latest_blockhash(),
    );
    svm.send_transaction(tx)
        .expect("registering a solver should succeed");
}

/// [`setup_init`] plus a freshly registered, funded `solver`, returned alongside
/// the fee `payer`. `payer` funds the test's setup transactions (creating orders,
/// funding buffers). `solver` authorizes settlements and must sign them; it is
/// airdropped so it can submit and pay for the settlement itself.
pub fn setup_settle_ready() -> (LiteSVM, Pubkey, Keypair, Keypair) {
    let (mut svm, params) = setup_init();
    let solver = unique_keypair();
    register_solver(&mut svm, &params, &solver.pubkey());
    svm.airdrop(&solver.pubkey(), 1_000_000_000)
        .expect("airdrop to solver should succeed");
    let InitializedParams {
        program_id, payer, ..
    } = params;
    (svm, program_id, payer, solver)
}

/// Sign `ix` with `fee_payer` as the transaction fee payer and
/// `owner` as the keypair filling the `owner` slot. Tests pass
/// two distinct keypairs to keep these roles independent.
pub fn signed_tx(
    svm: &LiteSVM,
    fee_payer: &Keypair,
    owner: &Keypair,
    ix: impl Into<Instruction>,
) -> Transaction {
    let mut instructions = [ix.into()];
    active_token::retarget(&mut instructions);
    Transaction::new_signed_with_payer(
        &instructions,
        Some(&fee_payer.pubkey()),
        &[fee_payer, owner],
        svm.latest_blockhash(),
    )
}

/// Put `ix` in a transaction that [`INITIALIZER`] pays for and signs, as `just
/// deploy` sends `Initialize`. Tests don't hold the initializer's key, so its
/// signature is left blank and only an SVM with sigverify set to false
/// accepts the transaction.
pub fn initializer_tx(svm: &LiteSVM, ix: impl Into<Instruction>) -> Transaction {
    let message =
        Message::new_with_blockhash(&[ix.into()], Some(&INITIALIZER), &svm.latest_blockhash());
    Transaction::new_unsigned(message)
}

/// Assemble `instructions` into a transaction with `payer` as fee payer, signed
/// by `payer` and `additional_signers`, and aimed at the active token program.
///
/// Private, so every test submits through [`send`] or [`send_metered`] and a
/// metered test measures exactly the transaction its unmetered twin sends.
fn assemble_tx(
    svm: &LiteSVM,
    payer: &Keypair,
    additional_signers: &[&Keypair],
    instructions: &[Instruction],
) -> Transaction {
    let mut instructions = Vec::from(instructions);
    let mut signers = vec![payer];
    signers.extend_from_slice(additional_signers);
    active_token::retarget(&mut instructions);
    Transaction::new_signed_with_payer(
        &instructions,
        Some(&payer.pubkey()),
        &signers,
        svm.latest_blockhash(),
    )
}

/// Assemble `instructions` into a transaction signed by `payer` and submit it,
/// surfacing only the transaction-level error on failure (dropping the success
/// metadata's error wrapper).
#[track_caller]
pub fn send(
    svm: &mut LiteSVM,
    payer: &Keypair,
    instructions: &[Instruction],
) -> Result<TransactionMetadata, TransactionError> {
    send_with_signers(svm, payer, &[], instructions)
}

/// [`send`], with `additional_signers` signing alongside `payer`, for the
/// instructions that need a signature from an account other than the payer (a
/// freshly created mint or token account signing for its own allocation).
#[track_caller]
pub fn send_with_signers(
    svm: &mut LiteSVM,
    payer: &Keypair,
    additional_signers: &[&Keypair],
    instructions: &[Instruction],
) -> Result<TransactionMetadata, TransactionError> {
    let tx = assemble_tx(svm, payer, additional_signers, instructions);
    svm.send_transaction(tx).map_err(|failed| failed.err)
}

/// [`send`], metered: submits the very same transaction and records it under
/// `label`. Lets a test that assembles a multi-instruction transaction (a
/// `[BeginSettle, FinalizeSettle]` pair) be benchmarked without restating how
/// that transaction is built.
#[track_caller]
pub fn send_metered(
    svm: &mut LiteSVM,
    payer: &Keypair,
    instructions: &[Instruction],
    label: benchmark::BenchLabel,
) -> Result<TransactionMetadata, TransactionError> {
    let tx = assemble_tx(svm, payer, &[], instructions);
    benchmark::send_transaction_metered(svm, tx, label).map_err(|failed| failed.err)
}
