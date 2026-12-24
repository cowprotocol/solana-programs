use anyhow::Context as _;
use clap::{Args as ClapArgs, Parser, Subcommand};
use cow_settlement_client::{
    cow_settlement_interface::{
        data::intent::{Asset, Flags, OrderIntent, OrderKind, TokenAsset},
        pda::{buffer::find_buffer_pda, order::find_order_pda},
        Pubkey,
    },
    instruction::CreateSettlementOwnedOrder,
};
use spl_token_interface::native_mint;

use super::create_order::{parse_terms, resolve_amount, CommonArgs, OrderTerms};
use super::Context;
use crate::utils::{
    self,
    output::{print_summary, uid_hex},
    parsing::KeypairArg,
    pda::find_state_pda,
    token::resolve_mint,
};

#[derive(Parser)]
pub struct SettlementOwnedOrderArgs {
    #[command(subcommand)]
    command: SettlementOwnedOrderCommand,
}

#[derive(Subcommand)]
enum SettlementOwnedOrderCommand {
    #[command(about = "Sell exactly N of a buffered token (e.g. `... sell 1.0 <mint> for USDC`)")]
    Sell(TermsArgs),
    #[command(
        about = "Buy exactly N of a token with a buffered one (e.g. `... buy 1.0 USDC with <mint>`)"
    )]
    Buy(TermsArgs),
}

#[derive(ClapArgs)]
#[command(long_about = "\
Create an order owned by the settlement state PDA, which sells tokens held in \
the sell token's buffer and sends the proceeds to --recipient. The order is \
authorized by the settlement-owned-order authority, which must sign. The terms \
take the same forms as `cow sell` / `cow buy`; the sell token must be a mint \
(or WSOL, or a known symbol), and is always sold out of its buffer. Native SOL \
can't be sold by an order, but buying SOL pays native SOL to --recipient \
(WSOL buys wrapped SOL into its token account).")]
pub struct TermsArgs {
    /// Order terms (tokens and/or amounts), as in `cow sell --help`
    #[arg(num_args = 2..=5)]
    terms: Vec<String>,

    /// Account receiving the bought tokens. Native SOL (a bare `SOL` buy
    /// token) is paid to it directly; other tokens go to its associated token
    /// account for the buy mint (created if missing), unless the buy token is
    /// a token-account address.
    #[arg(long)]
    recipient: Pubkey,

    /// Path to the settlement-owned-order authority keypair, which must sign
    /// (defaults to the payer keypair)
    #[arg(long)]
    authority: Option<KeypairArg>,

    #[command(flatten)]
    common: CommonArgs,
}

pub fn run(ctx: Context, args: SettlementOwnedOrderArgs) -> anyhow::Result<()> {
    let (kind, args) = match args.command {
        SettlementOwnedOrderCommand::Sell(args) => (OrderKind::Sell, args),
        SettlementOwnedOrderCommand::Buy(args) => (OrderKind::Buy, args),
    };
    let TermsArgs {
        terms,
        recipient,
        authority,
        common,
    } = args;

    let state_pda = find_state_pda(&ctx.program_id);
    let OrderTerms {
        sell_tok,
        sell_amount,
        buy_tok,
        buy_amount,
    } = parse_terms(kind, &terms)?;

    // Settlement-owned orders sell what the state PDA holds: the sell mint's
    // buffer.
    anyhow::ensure!(
        !sell_tok.eq_ignore_ascii_case("sol"),
        "settlement-owned orders can't sell native SOL. Use WSOL to sell the wrapped SOL \
         buffer, or the `WithdrawNativeSol` instruction to withdraw from the native SOL buffer"
    );
    let sell = resolve_mint(&ctx.rpc, sell_tok).context("sell token")?;
    let sell_account = find_buffer_pda(&ctx.program_id, &sell.mint).0;
    // A bare `SOL` buys native SOL, paid out to the recipient itself; `WSOL`
    // or a mint buys tokens into a token account.
    let (buy, buy_account, buy_decimals, create_buy_account) = if buy_tok
        .eq_ignore_ascii_case("sol")
    {
        (
            Asset::Native(recipient),
            recipient,
            native_mint::DECIMALS,
            None,
        )
    } else {
        let buy = utils::token::resolve(&ctx.rpc, &recipient, buy_tok).context("buy token")?;
        let asset = Asset::try_from(TokenAsset {
            mint: buy.handle.mint,
            token_account: buy.handle.account,
        })
        .map_err(|_| anyhow::anyhow!("buy mint {} is the native SOL marker", buy.handle.mint))?;
        (
            asset,
            buy.handle.account,
            buy.mint_data.decimals,
            buy.create_ata_ix(&ctx.payer()),
        )
    };

    let sell_amount =
        resolve_amount(sell_amount, sell.mint_data.decimals).context("sell amount")?;
    let buy_amount = resolve_amount(buy_amount, buy_decimals).context("buy amount")?;

    let intent = OrderIntent {
        owner: state_pda,
        sell: TokenAsset {
            mint: sell.mint,
            token_account: sell_account,
        },
        buy,
        sell_amount,
        buy_amount,
        valid_to: common.valid_to,
        flags: Flags {
            kind,
            partially_fillable: common.partially_fillable,
        },
        app_data: [0u8; 32],
    };

    let authority = ctx.signer_or(authority)?;
    let authority_pubkey = authority.pubkey();

    let mut ixs = Vec::new();
    ixs.extend(create_buy_account);
    ixs.push(
        CreateSettlementOwnedOrder {
            program_id: ctx.program_id,
            authority: authority_pubkey,
            created_by: ctx.payer(),
            intent: &intent,
        }
        .into(),
    );

    let submission = ctx.submit(&ixs, &[&authority])?;

    let uid = intent.uid();
    let (order_pda, _) = find_order_pda(&ctx.program_id, &uid);
    let uid_hex = uid_hex(&uid);
    print_summary(&submission.summary(&[
        ("orderPda", &order_pda),
        ("orderUid", &uid_hex),
        ("authority", &authority_pubkey),
        ("sellAccount", &sell_account),
        ("buyAccount", &buy_account),
    ]));

    Ok(())
}
