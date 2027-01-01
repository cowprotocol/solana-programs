use anyhow::Context as _;
use clap::Args;
use cow_settlement_client::{
    cow_settlement_interface::{
        data::intent::{Asset, OrderIntent},
        pda::buffer::{find_buffer_pda, find_native_sol_buffer_pda},
    },
    instruction::{
        BeginSettle, CreateBuffers, FinalizeSettle, FinalizedIntent, InitializedIntent, Pull,
        TokenProgram,
    },
    pda::order::DecodedOrderAccount,
};
use solana_instruction::Instruction;
use solana_pubkey::Pubkey;
use solana_rpc_client::{api::config::RpcTransactionConfig, rpc_client::RpcClient};
use solana_sdk::signature::Signature;
use spl_token_interface::native_mint;
use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::utils::output::print_summary;
use crate::utils::{
    parsing::OrderArg,
    token::{resolve_from_token_account, TokenAccountInfo},
};

use super::{Context, Proposed, Submission};

#[derive(Args)]
pub struct SettleArgs {
    /// Order UIDs (64-char hex) or PDA addresses (base58), one or more
    /// The order accounts are expected to have already been created on-chain (i.e. the CLI will not create the orders for you)
    #[arg(required = true, num_args = 1..)]
    orders: Vec<OrderArg>,

    /// Build and print the settlement without sending the transaction on-chain
    #[arg(long)]
    dry_run: bool,
}

/// What happened to the settlement transaction, as reported by
/// [`print_settlement_summary`].
enum SettleOutcome {
    /// Sent on-chain and confirmed.
    Sent { sig: Signature, units_consumed: u64 },

    /// Proposed to a Squads multisig, to execute once approved.
    Proposed(Proposed),

    /// `--dry-run`: simulated without an error.
    Simulated { units_consumed: u64 },

    /// `--dry-run`: the simulation itself reverted.
    SimulationFailed {
        err: String,
        units_consumed: Option<u64>,
        logs: Vec<String>,
    },
}

impl SettleOutcome {
    /// The headline status line of the settlement summary.
    fn status_line(&self) -> String {
        match self {
            Self::Sent {
                sig,
                units_consumed,
            } => format!("settle: {sig} ({units_consumed} CU)"),
            Self::Proposed(Proposed {
                transaction_index,
                proposal,
                ..
            }) => {
                format!("settle: proposed as Squads transaction {transaction_index} ({proposal})")
            }
            Self::Simulated { units_consumed } => {
                format!("settle: dry run (simulated success, {units_consumed} CU)")
            }
            Self::SimulationFailed {
                err,
                units_consumed: Some(units_consumed),
                ..
            } => format!("settle: dry run (SIMULATION FAILED: {err}, {units_consumed} CU)"),
            Self::SimulationFailed { err, .. } => {
                format!("settle: dry run (SIMULATION FAILED: {err})")
            }
        }
    }
}

struct ResolvedIntent {
    /// The original order from the user
    data: OrderIntent,

    /// All the information about the sell account's TA and Mint
    sell: TokenAccountInfo,

    /// What the order is paid in
    buy: ResolvedBuy,
}

/// The buy side of an order, as needed to fund its payout.
enum ResolvedBuy {
    /// Paid out of the native SOL buffer's lamports, with no mint or token
    /// account involved.
    NativeSol,

    /// All the information about the buy account's TA and Mint
    Token(TokenAccountInfo),
}

impl fmt::Display for ResolvedBuy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NativeSol => f.write_str("native SOL"),
            Self::Token(token) => token.mint.fmt(f),
        }
    }
}

pub fn run(ctx: Context, args: SettleArgs) -> anyhow::Result<()> {
    let intents = resolve_intents(&ctx, &args)?;

    let mut all_ixs: Vec<Instruction> = vec![];
    prepare_setup_ixs(&ctx, &intents, &mut all_ixs)?;

    let pulls = compute_pulls(&ctx, &intents);

    let initialized_intents: Vec<_> = intents
        .iter()
        .zip(pulls.iter())
        .map(|(intent, pulls)| InitializedIntent {
            intent: &intent.data,
            pulls,
            use_transfer_checked: false,
        })
        .collect();

    let (begin_ix_index, finalize_ix_index) = u16::try_from(all_ixs.len())
        .ok()
        .and_then(|begin| Some((begin, begin.checked_add(1)?)))
        .context("too many instructions: begin/finalize index overflow")?;

    // `BeginSettle` is gated on a registered solver that signs. The fee payer
    // is assumed to be a solver.
    let solver = ctx.payer();
    let begin_ix = BeginSettle {
        program_id: ctx.program_id,
        solver,
        finalize_ix_index,
        only_token_program: None,
        orders: &initialized_intents,
        auction_id: 0,
    };

    // Send exactly each order's buy amount; any surplus tokens stay in the buffers.
    let settled: Vec<FinalizedIntent> = intents
        .iter()
        .map(|intent| FinalizedIntent {
            intent: &intent.data,
            amount: intent.data.buy_amount.get(),
            use_transfer_checked: false,
        })
        .collect();

    let finalize_ix = FinalizeSettle {
        program_id: ctx.program_id,
        begin_ix_index,
        only_token_program: None,
        orders: &settled,
    };

    all_ixs.push(begin_ix.into());
    all_ixs.push(finalize_ix.into());

    let outcome = if args.dry_run {
        // A reverting simulation is still a successful RPC call, with the program error in
        // `value.err` — without checking it a failed settlement reads as a successful dry run.
        let simulated = ctx
            .simulate(&all_ixs)
            .with_context(|| "dry run simulation of settlement transaction failed")?;

        match simulated.err {
            Some(err) => SettleOutcome::SimulationFailed {
                err: err.to_string(),
                units_consumed: simulated.units_consumed,
                logs: simulated.logs.unwrap_or_default(),
            },
            None => SettleOutcome::Simulated {
                units_consumed: simulated
                    .units_consumed
                    .context("simulation result doesn't include units_consumed")?,
            },
        }
    } else {
        let sig = match ctx
            .submit(&all_ixs, &[])
            .context("failed to submit the settlement")?
        {
            Submission::Sent(sig) => sig,
            Submission::Proposed(proposed) => {
                let outcome = SettleOutcome::Proposed(proposed);
                print_settlement_summary(&outcome, &intents);
                return Ok(());
            }
        };

        // `get_transaction` sends no commitment, so the node defaults to `finalized` and
        // returns null for a tx that is merely confirmed. Ask at the client's own
        // commitment instead, which is what `send_and_confirm_transaction` waited for.
        let tx_info = ctx
            .rpc
            .get_transaction_with_config(
                &sig,
                RpcTransactionConfig {
                    commitment: Some(ctx.rpc.commitment()),
                    ..Default::default()
                },
            )
            .with_context(|| format!("could not pull data of confirmed transaction {sig}"))?;

        SettleOutcome::Sent {
            sig,
            units_consumed: tx_info
                .transaction
                .meta
                .with_context(|| format!("transaction {sig} has no context"))?
                .compute_units_consumed
                .ok_or_else(|| {
                    anyhow::anyhow!("transaction meta doesn't include compute_units_consumed")
                })?,
        }
    };
    print_settlement_summary(&outcome, &intents);

    // The summary already spells out what went wrong; keep the exit code non-zero so a
    // failed dry run isn't mistaken for a passing one by whatever is driving the CLI.
    anyhow::ensure!(
        !matches!(outcome, SettleOutcome::SimulationFailed { .. }),
        "dry run simulation of settlement transaction failed",
    );

    Ok(())
}

/// Resolve each order input to its on-chain intent, then resolve the sell/buy
/// token accounts for every order to determine mint and anything else pertinent.
/// NOTE: Both `sell_token_account` and `buy_token_account` (unless the order
/// buys native SOL, which involves no token account) must exist as
/// there is no on-chain mechanism to identify the mint account needed to create
/// the ATA for the account if it doesn't exist
fn resolve_intents(ctx: &Context, args: &SettleArgs) -> anyhow::Result<Vec<ResolvedIntent>> {
    let intents = args
        .orders
        .iter()
        .map(|order| fetch_order_intent(&ctx.rpc, ctx, order))
        .collect::<anyhow::Result<Vec<_>>>()?;

    intents
        .into_iter()
        .map(|intent| {
            let buy = match &intent.buy {
                Asset::Native(_) => ResolvedBuy::NativeSol,
                Asset::TokenProgram(buy) => {
                    ResolvedBuy::Token(resolve_from_token_account(&ctx.rpc, &buy.token_account)?)
                }
            };
            Ok(ResolvedIntent {
                sell: resolve_from_token_account(&ctx.rpc, &intent.sell.token_account)?,
                buy,
                data: intent,
            })
        })
        .collect()
}

/// Tally `amount` for `token`'s mint in `tally`. The first time a mint is seen,
/// also check whether its buffer PDA already exists on-chain and register it for
/// creation if not. Buffers are grouped by token program, since a single
/// `CreateBuffer` instruction creates buffers for only one of them.
fn tally_and_register_buffer(
    ctx: &Context,
    tally: &mut HashMap<Pubkey, u64>,
    mint_buffers_to_create: &mut HashMap<TokenProgram, HashSet<Pubkey>>,
    token: &TokenAccountInfo,
    amount: u64,
) -> anyhow::Result<()> {
    let mint = token.mint;
    match tally.get(&mint) {
        Some(cur_amount) => {
            let new_amount = cur_amount
                .checked_add(amount)
                .with_context(|| format!("trade amount tally overflow for mint {mint}"))?;
            tally.insert(mint, new_amount);
        }
        None => {
            let (buffer_pda, _) = find_buffer_pda(&ctx.program_id, &mint);
            if ctx.rpc.get_account(&buffer_pda).is_err() {
                mint_buffers_to_create
                    .entry(token.token_program)
                    .or_default()
                    .insert(mint);
            }
            tally.insert(mint, amount);
        }
    }

    Ok(())
}

/// Create any missing buffer PDAs before the settle tx, and check that the
/// settlement is self-funding (see [`ensure_cow_balance`]) and that the native
/// SOL buffer can pay for it (see [`ensure_native_sol_buffer_covers`]).
fn prepare_setup_ixs(
    ctx: &Context,
    intents: &[ResolvedIntent],
    all_ixs: &mut Vec<Instruction>,
) -> anyhow::Result<()> {
    let mut sell_amount_pulled: HashMap<Pubkey, u64> = HashMap::new();
    let mut buy_amount_pushed: HashMap<Pubkey, u64> = HashMap::new();
    let mut native_sol_pushed: u64 = 0;
    let mut mint_buffers_to_create: HashMap<TokenProgram, HashSet<Pubkey>> = HashMap::new();

    for intent in intents {
        // for both the buy and sell token: we need to tally the total transfer amounts
        // if this is the first time we are seeing the token, we should also check the buffer account, and create it if necessary.
        tally_and_register_buffer(
            ctx,
            &mut sell_amount_pulled,
            &mut mint_buffers_to_create,
            &intent.sell,
            intent.data.sell_amount.get(),
        )?;
        let buy_amount = intent.data.buy_amount.get();
        match &intent.buy {
            // The native SOL buffer is created by `Initialize`, so there's
            // never one to create here.
            ResolvedBuy::NativeSol => {
                native_sol_pushed = native_sol_pushed
                    .checked_add(buy_amount)
                    .context("trade amount tally overflow for native SOL")?;
            }
            ResolvedBuy::Token(buy) => tally_and_register_buffer(
                ctx,
                &mut buy_amount_pushed,
                &mut mint_buffers_to_create,
                buy,
                buy_amount,
            )?,
        }
    }

    ensure_cow_balance(&sell_amount_pulled, &buy_amount_pushed, native_sol_pushed)?;
    if native_sol_pushed > 0 {
        ensure_native_sol_buffer_funded(ctx, native_sol_pushed)?;
    }

    for (token_program, mints) in mint_buffers_to_create {
        all_ixs.push(
            CreateBuffers {
                program_id: ctx.program_id,
                payer: ctx.payer(),
                token_program,
                mints: &mints.into_iter().collect::<Vec<_>>(),
            }
            .into(),
        );
    }

    Ok(())
}

/// Check that the orders can settle against each other: for every mint, the
/// amount the users sell into its buffer must cover the amount the settlement
/// pushes back out of it. Otherwise there is nothing to CoW the orders with and
/// the settlement would have to be funded from elsewhere.
///
/// This deliberately ignores whatever the buffers already hold, so a settlement
/// that would only work by spending pre-existing buffer balances is rejected
/// here rather than silently draining them.
///
/// Orders can't sell native SOL, so native SOL payouts are matched with the
/// wrapped SOL sold, on top of any wrapped SOL bought. That only makes the
/// settlement even in value: the lamports still come out of the native SOL
/// buffer (see [`ensure_native_sol_buffer_covers`]), while the wrapped SOL
/// sold stays in its own.
fn ensure_cow_balance(
    sell_amount_pulled: &HashMap<Pubkey, u64>,
    buy_amount_pushed: &HashMap<Pubkey, u64>,
    native_sol_pushed: u64,
) -> anyhow::Result<()> {
    if native_sol_pushed > 0 {
        let pulled = sell_amount_pulled
            .get(&native_mint::ID)
            .copied()
            .unwrap_or_default();
        let wrapped = buy_amount_pushed
            .get(&native_mint::ID)
            .copied()
            .unwrap_or_default();
        let pushed = native_sol_pushed
            .checked_add(wrapped)
            .context("trade amount tally overflow for native and wrapped SOL")?;
        anyhow::ensure!(
            pulled >= pushed,
            "orders can't be CoW'd: {native_sol_pushed} lamports of native SOL and {wrapped} of \
             wrapped SOL are bought, but only {pulled} of wrapped SOL is sold",
        );
    }

    for (mint, &pushed) in buy_amount_pushed {
        let pulled = sell_amount_pulled.get(mint).copied().unwrap_or_default();
        anyhow::ensure!(
            pulled >= pushed,
            "orders can't be CoW'd: mint {mint} needs {pushed} pushed out of its buffer \
             but only {pulled} is sold into it",
        );
    }

    Ok(())
}

/// Check that the native SOL buffer holds the lamports to pay out `pushed`.
fn ensure_native_sol_buffer_funded(ctx: &Context, pushed: u64) -> anyhow::Result<()> {
    let (buffer, _) = find_native_sol_buffer_pda(&ctx.program_id);
    let account = ctx.rpc.get_account(&buffer).with_context(|| {
        format!("native SOL buffer {buffer} not found (is the settlement program initialized?)")
    })?;
    let rent = ctx
        .rpc
        .get_minimum_balance_for_rent_exemption(account.data.len())
        .context("failed to fetch the rent of the native SOL buffer")?;
    ensure_native_sol_buffer_covers(&buffer, account.lamports, rent, pushed)
}

/// Check that paying `pushed` lamports out of the native SOL buffer leaves at
/// least its `rent` in place. The settlement would revert otherwise.
fn ensure_native_sol_buffer_covers(
    buffer: &Pubkey,
    balance: u64,
    rent: u64,
    pushed: u64,
) -> anyhow::Result<()> {
    let available = balance.saturating_sub(rent);
    anyhow::ensure!(
        available >= pushed,
        "native SOL buffer {buffer} can't pay out {pushed} lamports: it only has {available} on \
         top of its rent",
    );
    Ok(())
}

/// Compute the pull destinations for a settlement: every order's full sell
/// amount goes into the buffer PDA of its sell mint.
fn compute_pulls(ctx: &Context, intents: &[ResolvedIntent]) -> Vec<[Pull; 1]> {
    intents
        .iter()
        .map(|intent| {
            let (buffer_pda, _) = find_buffer_pda(&ctx.program_id, &intent.sell.mint);
            [Pull {
                destination: buffer_pda,
                amount: intent.data.sell_amount.get(),
            }]
        })
        .collect()
}

fn print_settlement_summary(outcome: &SettleOutcome, intents: &[ResolvedIntent]) {
    println!("{}", outcome.status_line());
    if let SettleOutcome::Proposed(proposed) = outcome {
        print_summary(&proposed.summary());
    }
    for (i, intent) in intents.iter().enumerate() {
        println!(
            "  order {i}: pulled {} (sell {}), pushed {} (buy {})",
            intent.data.sell_amount, intent.sell.mint, intent.data.buy_amount, intent.buy,
        );
    }

    // The amounts above are what the settlement *would* have moved, so the logs go last
    // to explain why it didn't.
    if let SettleOutcome::SimulationFailed { logs, .. } = outcome {
        if logs.is_empty() {
            println!("  (simulation returned no logs)");
        } else {
            println!("  simulation logs:");
            for line in logs {
                println!("    {line}");
            }
        }
    }
}

fn fetch_order_intent(
    rpc: &RpcClient,
    ctx: &Context,
    order: &OrderArg,
) -> anyhow::Result<OrderIntent> {
    let pda = order.pda(&ctx.program_id);
    let data = rpc
        .get_account_data(&pda)
        .with_context(|| format!("failed to get order account data for {pda}"))?;
    let order_account = DecodedOrderAccount::try_from(data.as_slice()).map_err(|e| {
        anyhow::anyhow!(
            "failed to decode order at {pda} ({} bytes): {e:?}",
            data.len()
        )
    })?;
    Ok(order_account.intent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_line_distinguishes_simulated_success_from_failure() {
        let ok = SettleOutcome::Simulated {
            units_consumed: 1234,
        }
        .status_line();
        assert_eq!(ok, "settle: dry run (simulated success, 1234 CU)");

        let failed = SettleOutcome::SimulationFailed {
            err: "Error processing Instruction 1: custom program error: 0x2".to_string(),
            units_consumed: Some(99),
            logs: vec![],
        }
        .status_line();
        assert!(
            failed.contains("SIMULATION FAILED") && failed.contains("custom program error: 0x2"),
            "failure should be reported in the status line: {failed}"
        );
        assert!(
            !failed.contains("success"),
            "a reverting simulation must not read as a success: {failed}"
        );
    }

    #[test]
    fn status_line_omits_compute_units_when_simulation_reports_none() {
        let line = SettleOutcome::SimulationFailed {
            err: "AccountNotFound".to_string(),
            units_consumed: None,
            logs: vec![],
        }
        .status_line();
        assert_eq!(line, "settle: dry run (SIMULATION FAILED: AccountNotFound)");
    }

    #[test]
    fn cow_balance_accepts_covered_and_exact_mints() {
        let a = Pubkey::new_unique();
        let b = Pubkey::new_unique();
        // `a` is oversold (the surplus stays in its buffer), `b` matches exactly.
        let sold = HashMap::from([(a, 100), (b, 50)]);
        let bought = HashMap::from([(a, 90), (b, 50)]);
        assert!(ensure_cow_balance(&sold, &bought, 0).is_ok());
    }

    #[test]
    fn cow_balance_rejects_undersold_mint() {
        let mint = Pubkey::new_unique();
        let sold = HashMap::from([(mint, 10)]);
        let bought = HashMap::from([(mint, 11)]);
        let err = ensure_cow_balance(&sold, &bought, 0)
            .expect_err("pushing more than is sold can't be CoW'd")
            .to_string();
        assert!(err.contains("can't be CoW'd"), "unexpected error: {err}");
    }

    #[test]
    fn cow_balance_rejects_mint_that_is_only_bought() {
        // A mint nobody sells has nothing in its buffer to push from.
        let bought = HashMap::from([(Pubkey::new_unique(), 1)]);
        assert!(ensure_cow_balance(&HashMap::new(), &bought, 0).is_err());
    }

    #[test]
    fn cow_balance_matches_native_sol_with_wrapped_sol_sold() {
        let sold = HashMap::from([(native_mint::ID, 100)]);
        assert!(ensure_cow_balance(&sold, &HashMap::new(), 100).is_ok());
        assert!(ensure_cow_balance(&sold, &HashMap::new(), 101).is_err());
        // Selling another token doesn't fund a native SOL payout.
        let sold = HashMap::from([(Pubkey::new_unique(), 100)]);
        assert!(ensure_cow_balance(&sold, &HashMap::new(), 1).is_err());
    }

    #[test]
    fn cow_balance_counts_native_and_wrapped_sol_bought_together() {
        // Each payout is covered on its own, but the same wrapped SOL can't
        // fund both.
        let sold = HashMap::from([(native_mint::ID, 100)]);
        let bought = HashMap::from([(native_mint::ID, 60)]);
        assert!(ensure_cow_balance(&sold, &bought, 40).is_ok());
        assert!(ensure_cow_balance(&sold, &bought, 41).is_err());
        let bought = HashMap::from([(native_mint::ID, u64::MAX)]);
        assert!(ensure_cow_balance(&sold, &bought, 1).is_err());
    }

    #[test]
    fn native_sol_buffer_keeps_its_rent() {
        let buffer = Pubkey::new_unique();
        assert!(ensure_native_sol_buffer_covers(&buffer, 150, 50, 100).is_ok());
        assert!(ensure_native_sol_buffer_covers(&buffer, 150, 50, 101).is_err());
        // A balance below rent has nothing to pay out.
        assert!(ensure_native_sol_buffer_covers(&buffer, 10, 50, 1).is_err());
    }
}
