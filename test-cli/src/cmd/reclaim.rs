use anyhow::Context as _;
use clap::Args as ClapArgs;
use cow_settlement_client::cow_settlement_interface::{
    data::order::OrderAccount, instruction::reclaim_order::ReclaimOrder, parse_settlement_error,
};
use solana_pubkey::Pubkey;
use solana_rpc_client::api::client_error::Error as ClientError;
use solana_sdk::{account::Account, transaction::TransactionError};

use crate::cmd::Context;
use crate::utils::{
    output::{print_failures, print_summary},
    parsing::OrderArg,
};

#[derive(ClapArgs)]
pub struct ReclaimArgs {
    /// The orders to close, each a base58 order PDA or a 64-char hex UID.
    #[arg(required = true)]
    orders: Vec<OrderArg>,
}

struct ResolvedOrder {
    /// The order as given on the command line.
    arg: OrderArg,
    /// Its on-chain account address.
    pda: Pubkey,
    /// The account found at `pda`.
    account: Account,
}

/// Reclaims the orders in a single transaction. Errors if the order's reclaim
/// recipients couldn't be read, or the account is not owned by the settlement
/// program.
pub fn run(ctx: Context, args: ReclaimArgs) -> anyhow::Result<()> {
    let orders: Vec<ResolvedOrder> = {
        let pdas: Vec<Pubkey> = args
            .orders
            .iter()
            .map(|order| order.pda(&ctx.program_id))
            .collect();
        let accounts = ctx
            .rpc
            .get_multiple_accounts(&pdas)
            .context("failed to fetch order accounts")?;
        args.orders
            .iter()
            .zip(pdas)
            .zip(accounts)
            .map(|((&arg, pda), account)| {
                let account = account
                    .context("order account not found")
                    .with_context(|| format!("bad order {arg}, nothing was reclaimed"))?;
                anyhow::Ok(ResolvedOrder { arg, pda, account })
            })
            .collect::<anyhow::Result<Vec<_>>>()?
    };

    let mut ixs = Vec::new();
    for order in &orders {
        let reclaim_recipient = reclaim_recipient(&order.account, &ctx.program_id)
            .with_context(|| format!("bad order {}, nothing was reclaimed", order.arg))?;
        ixs.push(
            ReclaimOrder {
                program_id: ctx.program_id,
                order_pda: order.pda,
                reclaim_recipient,
                owner: Some(ctx.payer()),
            }
            .instruction(),
        );
    }

    let submission = ctx.submit(&ixs, &[]).map_err(|e| {
        // If the transaction failed, try to introspect and neatly print out the failing error.
        // Only a sent transaction's instructions line up with the orders.
        let tx_err = e
            .downcast_ref::<ClientError>()
            .and_then(ClientError::get_transaction_error);
        if let (None, Some(TransactionError::InstructionError(index, err))) = (&ctx.squads, tx_err)
        {
            if let Some(order) = orders.get(usize::from(index)) {
                let reason = match parse_settlement_error(err) {
                    Ok(err) => format!("{err:?}"),
                    Err(err) => err.to_string(),
                };
                print_failures(&[(&order.arg.to_string(), &reason)]);
            }
        }
        e.context("nothing was reclaimed")
    })?;

    let mut summary = submission.summary(&[]);
    summary.extend(
        orders
            .iter()
            .map(|order| ("orderPda", &order.pda as &dyn ToString)),
    );
    print_summary(&summary);

    Ok(())
}

/// The `created_by` account recorded in an order, which the program requires
/// as the reclaim recipient. Fails if `account` isn't an order owned by
/// `program_id`.
fn reclaim_recipient(account: &Account, program_id: &Pubkey) -> anyhow::Result<Pubkey> {
    anyhow::ensure!(
        account.owner == *program_id,
        "account is owned by {}",
        account.owner
    );
    let order = OrderAccount::attach(&account.data[..])
        .map_err(|e| anyhow::anyhow!("account data is not an order: {e}"))?;
    Ok(order.created_by())
}
