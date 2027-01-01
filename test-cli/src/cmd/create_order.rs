use anyhow::Context as _;
use clap::{Args as ClapArgs, Parser};
use cow_settlement_client::{
    cow_settlement_interface::{
        data::intent::{Asset, Flags, OrderIntent, OrderKind, TokenAsset},
        pda::order::find_order_pda,
    },
    instruction::CreateOrder,
};
use solana_instruction::Instruction;
use solana_pubkey::Pubkey;
use solana_rpc_client::rpc_client::RpcClient;
use spl_token_interface::native_mint;
use std::num::NonZeroU64;
use std::time::{SystemTime, UNIX_EPOCH};

use super::Context;
use crate::utils::{
    self,
    output::{print_summary, uid_hex},
    token::TokenAccountDetails,
};

#[derive(ClapArgs)]
pub(crate) struct CommonArgs {
    /// Unix timestamp after which the order expires (defaults to 5 minutes from now)
    #[arg(long, default_value_t = valid_to_in(300))]
    pub valid_to: u32,

    /// Allow partial fills across multiple settlements
    #[arg(long)]
    pub partially_fillable: bool,
}

#[derive(Parser)]
#[command(long_about = "\
Create an order to sell or buy exactly N token, per the subcommand used \
(`cow sell` / `cow buy`). This only creates the order on-chain; it does not \
itself execute the swap. Supported forms:

  cow sell 1.0 SOL USDC             sell exactly 1.0 SOL, receive any USDC
  cow sell 1.0 SOL 50.0 USDC        sell exactly 1.0 SOL, receive ≥ 50.0 USDC
  cow sell 1.0 SOL for 50.0 USDC    same as before, but more english
  cow sell 1.0 USDC                 sell 1.0 USDC into SOL (SOL implied as buy token)
  cow buy 1.0 SOL 100.0 USDC        buy exactly 1.0 SOL, spend at most 100.0 USDC
  cow buy 1.0 SOL for 100.0 USDC    same as before, but more english
  cow buy 1.0 SOL USDC              buy exactly 1.0 SOL, spending any USDC
  cow buy 1.0 USDC                  buy 1.0 USDC, selling any amount of SOL (implied)

Tokens can be a builtin symbol (SOL, WSOL, USDC), a mint address, or a token-account address.

Buying SOL pays native SOL straight to the payer; buying WSOL pays wrapped SOL into its token \
account. Orders can only sell tokens, so selling SOL wraps it first.")]
pub struct BuyOrSellArgs {
    /// Remaining terms (tokens and/or an amount) — run with --help for supported forms
    #[arg(num_args = 2..=5)]
    terms: Vec<String>,

    #[command(flatten)]
    common: CommonArgs,
}

pub fn run_sell(ctx: Context, args: BuyOrSellArgs) -> anyhow::Result<()> {
    let BuyOrSellArgs { terms, common } = args;
    let parsed = parse(&ctx, OrderKind::Sell, &terms)?;
    execute(ctx, parsed, common)
}

pub fn run_buy(ctx: Context, args: BuyOrSellArgs) -> anyhow::Result<()> {
    let BuyOrSellArgs { terms, common } = args;
    let parsed = parse(&ctx, OrderKind::Buy, &terms)?;
    execute(ctx, parsed, common)
}

/// Fully resolved and in sell/buy order — `parse` applies the buy-side flip
/// and does token/amount resolution, so `execute` just builds instructions.
struct ParsedOrder {
    kind: OrderKind,
    sell: TokenAccountDetails,
    sell_amount: NonZeroU64,
    sell_is_sol: bool,
    buy: BuySide,
    buy_amount: NonZeroU64,
}

/// The buy side of an order: what it buys and where the proceeds go.
pub(crate) struct BuySide {
    pub asset: Asset,
    /// The account receiving the proceeds: a token account, or the recipient
    /// itself for native SOL.
    pub account: Pubkey,
    pub decimals: u8,
    /// Creates `account` if it's a token account that doesn't exist yet.
    pub create_account_ix: Option<Instruction>,
}

/// Resolve a user-supplied buy token, with the proceeds going to `recipient`.
///
/// A bare `SOL` buys native SOL, paid out to the recipient itself; `WSOL` or a
/// mint buys tokens into a token account, which `payer` funds if it's missing.
pub(crate) fn resolve_buy_side(
    rpc: &RpcClient,
    recipient: &Pubkey,
    payer: &Pubkey,
    buy_tok: &str,
) -> anyhow::Result<BuySide> {
    if buy_tok.eq_ignore_ascii_case("sol") {
        return Ok(BuySide {
            asset: Asset::Native(*recipient),
            account: *recipient,
            decimals: native_mint::DECIMALS,
            create_account_ix: None,
        });
    }

    let buy = utils::token::resolve(rpc, recipient, buy_tok).context("buy token")?;
    let asset = Asset::try_from(TokenAsset {
        mint: buy.handle.mint,
        token_account: buy.handle.account,
    })
    .map_err(|_| anyhow::anyhow!("buy mint {} is the native SOL marker", buy.handle.mint))?;
    Ok(BuySide {
        asset,
        account: buy.handle.account,
        decimals: buy.mint_data.decimals,
        create_account_ix: buy.create_ata_ix(payer),
    })
}

/// Resolve a side's amount. An explicit amount must be non-zero (a typed `0`
/// errors); an omitted one (the open-ended forms, `None`) defaults to 1, the
/// smallest limit a non-zero order allows.
pub(crate) fn resolve_amount(amount: Option<&str>, decimals: u8) -> anyhow::Result<NonZeroU64> {
    let Some(amount) = amount else {
        return Ok(NonZeroU64::MIN);
    };
    let raw = spl_token::try_ui_amount_into_amount(amount.to_string(), decimals)
        .map_err(|_| anyhow::anyhow!("invalid value {amount:?}"))?;
    NonZeroU64::new(raw).context("must be non-zero")
}

/// Parsed input used to construct an order from arguments.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct OrderTerms<'a> {
    pub sell_tok: &'a str,
    pub sell_amount: Option<&'a str>,
    pub buy_tok: &'a str,
    pub buy_amount: Option<&'a str>,
}

/// Split `terms` (see [`BuyOrSellArgs`] for the supported forms) into the
/// sell and buy side of a `kind` order.
pub(crate) fn parse_terms(kind: OrderKind, terms: &[String]) -> anyhow::Result<OrderTerms<'_>> {
    let term_refs: Vec<&str> = terms.iter().map(String::as_str).collect();
    let terms = &term_refs[..];

    // first two terms are always the same
    let [a_amount, a_tok, ..] = terms else {
        anyhow::bail!(
            "must provide at least an amount and a token; run `cow sell --help` for usage"
        );
    };

    // next token could be "for" or "with" (ignored), a second token, or a numeric amount

    // a/b are in the order the user typed them, not sell/buy order. The counter
    // amount is optional: an omitted one (the open-ended forms) is `None`.
    let (b_tok, b_amount): (&str, Option<&str>) = match terms[2..] {
        [] => ("SOL", None),
        ["for" | "with", b] => (b, None),
        ["for" | "with", buy_amount, b] => (b, Some(buy_amount)),
        [b] => (b, None),
        [buy_amount, b] => (b, Some(buy_amount)),
        _ => anyhow::bail!(
            "cannot interpret {:?}; run `cow sell --help` for usage",
            terms
        ),
    };

    // The exact side (`a_amount`) is always given; only the counter side can be
    // omitted.
    Ok(match kind {
        OrderKind::Sell => OrderTerms {
            sell_tok: a_tok,
            sell_amount: Some(a_amount),
            buy_tok: b_tok,
            buy_amount: b_amount,
        },
        OrderKind::Buy => OrderTerms {
            sell_tok: b_tok,
            sell_amount: b_amount,
            buy_tok: a_tok,
            buy_amount: Some(a_amount),
        },
    })
}

fn parse(ctx: &Context, kind: OrderKind, terms: &[String]) -> anyhow::Result<ParsedOrder> {
    let OrderTerms {
        sell_tok,
        sell_amount: sell_amount_str,
        buy_tok,
        buy_amount: buy_amount_str,
    } = parse_terms(kind, terms)?;

    let sell = utils::token::resolve(&ctx.rpc, &ctx.payer(), sell_tok)?;
    let buy = resolve_buy_side(&ctx.rpc, &ctx.payer(), &ctx.payer(), buy_tok)?;

    let sell_amount =
        resolve_amount(sell_amount_str, sell.mint_data.decimals).context("sell amount")?;
    let buy_amount = resolve_amount(buy_amount_str, buy.decimals).context("buy amount")?;

    Ok(ParsedOrder {
        kind,
        sell_is_sol: sell_tok.eq_ignore_ascii_case("sol"),
        sell,
        sell_amount,
        buy,
        buy_amount,
    })
}

fn execute(ctx: Context, parsed: ParsedOrder, common: CommonArgs) -> anyhow::Result<()> {
    let ParsedOrder {
        kind,
        sell,
        sell_amount,
        sell_is_sol,
        buy,
        buy_amount,
    } = parsed;

    // If the sell token is SOL, wrap it into the payer's WSOL ATA first.
    // NOTE: later this will be swapped for the solflow program.
    let mut ixs = Vec::new();

    if sell_is_sol {
        let (wsol_ata, wrap_ixs) =
            utils::spl_instructions::wrap_sol(&ctx.rpc, &ctx.payer(), sell_amount.get())?;
        assert_eq!(wsol_ata, sell.handle.account, "resolved WSOL ATA mismatch");
        ixs.extend(wrap_ixs);
    }

    // Create the account on the buy side if necessary
    ixs.extend(buy.create_account_ix);

    // Approve the settlement state PDA to pull sell tokens on the user's behalf.
    ixs.push(utils::spl_instructions::approve(
        &ctx.program_id,
        &sell.handle,
        &ctx.payer(),
        sell_amount.get(),
    )?);

    let intent = OrderIntent {
        owner: ctx.payer(),
        sell: TokenAsset {
            mint: sell.handle.mint,
            token_account: sell.handle.account,
        },
        buy: buy.asset,
        sell_amount,
        buy_amount,
        valid_to: common.valid_to,
        flags: Flags {
            kind,
            partially_fillable: common.partially_fillable,
        },
        app_data: [0u8; 32],
    };

    let uid = intent.uid();
    let (order_pda, _) = find_order_pda(&ctx.program_id, &uid);

    // owner == created_by: the payer both owns the order and funds the rent.
    let create_order_ix = CreateOrder {
        program_id: ctx.program_id,
        owner: ctx.payer(),
        created_by: ctx.payer(),
        intent: &intent,
    };

    ixs.push(create_order_ix.into());

    let submission = ctx.submit(&ixs, &[])?;

    let uid_hex = uid_hex(&uid);

    print_summary(&submission.summary(&[("orderPda", &order_pda), ("orderUid", &uid_hex)]));

    Ok(())
}

/// Returns the current unix timestamp plus `secs_from_now`, saturating at `u32::MAX`.
fn valid_to_in(secs_from_now: u64) -> u32 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    u32::try_from(now.saturating_add(secs_from_now)).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terms(kind: OrderKind, input: &str) -> anyhow::Result<(String, String, String, String)> {
        let input: Vec<String> = input.split_whitespace().map(str::to_owned).collect();
        let OrderTerms {
            sell_tok,
            sell_amount,
            buy_tok,
            buy_amount,
        } = parse_terms(kind, &input)?;
        let amount = |a: Option<&str>| a.unwrap_or("-").to_owned();
        Ok((
            sell_tok.to_owned(),
            amount(sell_amount),
            buy_tok.to_owned(),
            amount(buy_amount),
        ))
    }

    #[test]
    fn resolve_buy_side_pays_native_sol_to_the_recipient_without_rpc() {
        // An unreachable endpoint: there is no token account to look up.
        let rpc = RpcClient::new("http://127.0.0.1:0".to_owned());
        let recipient = Pubkey::new_unique();
        for symbol in ["SOL", "sol"] {
            let buy =
                resolve_buy_side(&rpc, &recipient, &Pubkey::new_unique(), symbol).expect(symbol);
            assert_eq!(buy.asset, Asset::Native(recipient), "{symbol}");
            assert_eq!(buy.account, recipient, "{symbol}");
            assert_eq!(buy.decimals, 9, "{symbol}");
            assert!(buy.create_account_ix.is_none(), "{symbol}");
        }
    }

    #[test]
    fn resolve_buy_side_still_looks_up_wrapped_sol() {
        // Unlike `SOL`, `WSOL` names a mint, so resolving it needs the network.
        let rpc = RpcClient::new("http://127.0.0.1:0".to_owned());
        let owner = Pubkey::new_unique();
        assert!(resolve_buy_side(&rpc, &owner, &owner, "WSOL").is_err());
    }

    #[test]
    fn parse_terms_reads_every_sell_form() {
        for (input, expected) in [
            ("1.0 SOL USDC", ("SOL", "1.0", "USDC", "-")),
            ("1.0 SOL 50.0 USDC", ("SOL", "1.0", "USDC", "50.0")),
            ("1.0 SOL for 50.0 USDC", ("SOL", "1.0", "USDC", "50.0")),
            ("1.0 SOL for USDC", ("SOL", "1.0", "USDC", "-")),
            ("1.0 USDC", ("USDC", "1.0", "SOL", "-")),
        ] {
            let (s, sa, b, ba) = expected;
            assert_eq!(
                terms(OrderKind::Sell, input).unwrap(),
                (s.into(), sa.into(), b.into(), ba.into()),
                "{input}"
            );
        }
    }

    #[test]
    fn parse_terms_flips_buy_forms_into_sell_buy_order() {
        for (input, expected) in [
            ("1.0 SOL 100.0 USDC", ("USDC", "100.0", "SOL", "1.0")),
            ("1.0 SOL with 100.0 USDC", ("USDC", "100.0", "SOL", "1.0")),
            ("1.0 SOL USDC", ("USDC", "-", "SOL", "1.0")),
            ("1.0 USDC", ("SOL", "-", "USDC", "1.0")),
        ] {
            let (s, sa, b, ba) = expected;
            assert_eq!(
                terms(OrderKind::Buy, input).unwrap(),
                (s.into(), sa.into(), b.into(), ba.into()),
                "{input}"
            );
        }
    }

    #[test]
    fn parse_terms_rejects_too_few_or_unrecognized_terms() {
        assert!(terms(OrderKind::Sell, "1.0").is_err());
        assert!(terms(OrderKind::Sell, "1.0 SOL to 2.0 USDC").is_err());
    }
}
