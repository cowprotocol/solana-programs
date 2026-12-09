//! Integration tests for settling a settlement-owned order, one owned by the
//! state PDA. The happy path draws buffered fees out through the ordinary
//! `[BeginSettle, FinalizeSettle]` pair with no settlement-side code of its own.
//! The confinement test shows the flip side: because the settlement-owned-order
//! authority can only create orders owned by the state PDA, such an order can
//! only ever sell an account the state PDA owns, so it can never reach user
//! funds.

use crate::common::{
    assert_instruction_error,
    benchmark::BenchLabel,
    buffer,
    order::{buy_account, buy_mint, read_order, OrderBuilder},
    register_solver, send, send_metered,
    settlement::{build_staged_settlement, StagedOrder},
    setup_init, token, unique_keypair,
};
use cow_settlement_client::instruction::Pull;
use cow_settlement_interface::{pda::order::find_order_pda, SettlementError};
use solana_sdk::signer::Signer;

mod common;

#[test]
fn settling_a_settlement_owned_order_withdraws_the_buffered_fees() {
    let (mut svm, params) = setup_init();

    // A registered, funded solver settles the order.
    let solver = unique_keypair();
    register_solver(&mut svm, &params, &solver.pubkey());
    svm.airdrop(&solver.pubkey(), 1_000_000_000)
        .expect("airdrop to solver should succeed");

    // The fee buffer holds 1_000_000 of the fee mint; the order sells all of it
    // for 500_000 of the buy mint, delivered to the treasury.
    const FEES: u64 = 1_000_000;
    const PROCEEDS: u64 = 500_000;
    let intent = OrderBuilder::new(&mut svm, &params.program_id, &params.payer)
        .settlement_owned_order(&params.settlement_owned_order)
        .sell_amount(FEES)
        .buy_amount(PROCEEDS)
        .build();

    // Fund the fee buffer the order sells out of.
    buffer::ensure_funded(
        &mut svm,
        &params.program_id,
        &params.payer,
        &intent.sell.mint,
        FEES,
    );

    let fee_recipient =
        token::create_token_account(&mut svm, &params.payer, &intent.sell.mint, &solver.pubkey());
    buffer::ensure_funded(
        &mut svm,
        &params.program_id,
        &params.payer,
        &buy_mint(&intent),
        PROCEEDS,
    );
    let staged = StagedOrder {
        intent: intent.clone(),
        pulls: vec![Pull {
            destination: fee_recipient,
            amount: FEES,
        }],
        amount_out: PROCEEDS,
    };
    let instructions =
        build_staged_settlement(&params.program_id, &solver.pubkey(), &[staged], vec![], &[]);
    send_metered(&mut svm, &solver, &instructions, BenchLabel::Settle)
        .expect("settling the settlement-owned order should succeed");

    // The fees left the buffer for the solver, and the proceeds reached the
    // treasury out of the buy buffer.
    assert_eq!(
        token::balance(&svm, &intent.sell.token_account),
        0,
        "the fee buffer is drained"
    );
    assert_eq!(
        token::balance(&svm, &fee_recipient),
        FEES,
        "the solver received the fees"
    );
    assert_eq!(
        token::balance(&svm, &buy_account(&intent)),
        PROCEEDS,
        "the treasury received the proceeds"
    );
    assert_eq!(
        token::balance(
            &svm,
            &buffer::buffer_pda(&params.program_id, &buy_mint(&intent),)
        ),
        0,
        "the buy buffer paid out the proceeds"
    );

    // The order records the fill.
    let (order_pda, _) = find_order_pda(&params.program_id, &intent.uid());
    let decoded = read_order(&svm, &order_pda);
    assert_eq!(decoded.amount_withdrawn, FEES);
    assert_eq!(decoded.amount_received, PROCEEDS);
}

/// Forcing `intent.owner` to be the state PDA means a settlement-owned order can only
/// sell an account the state PDA owns.
/// However, we can still point the order at a user token account instead:
/// creating it still succeeds (the sell account isn't checked), but settling
/// reverts, so the settlement-owned-order authority can never reach funds that aren't
/// controlled by the state PDA.
#[test]
fn a_settlement_owned_order_cannot_sell_an_account_the_state_pda_doesnt_own() {
    let (mut svm, params) = setup_init();

    let solver = unique_keypair();
    register_solver(&mut svm, &params, &solver.pubkey());
    svm.airdrop(&solver.pubkey(), 1_000_000_000)
        .expect("airdrop to solver should succeed");

    const FUNDS: u64 = 1_000_000;
    const PROCEEDS: u64 = 500_000;

    // A victim account the state PDA doesn't own, holding real funds.
    let sell_mint = token::create_mint(&mut svm, &params.payer);
    let victim = unique_keypair();
    let victim_account =
        token::create_token_account(&mut svm, &params.payer, &sell_mint, &victim.pubkey());
    token::mint_to(&mut svm, &params.payer, &sell_mint, &victim_account, FUNDS);

    // A settlement-owned order owned by the state PDA (as the program forces),
    // but selling out of the victim's account rather than a buffer. Creation
    // succeeds: the sell account isn't validated until settlement.
    let intent = OrderBuilder::new(&mut svm, &params.program_id, &params.payer)
        .settlement_owned_order(&params.settlement_owned_order)
        .sell_token_account(&victim_account)
        .sell_amount(FUNDS)
        .buy_amount(PROCEEDS)
        .build();

    // Stage a settlement exactly as a solver would, with a well-formed buy side
    // so the sell-side ownership check is what rejects it.
    let recipient =
        token::create_token_account(&mut svm, &params.payer, &sell_mint, &solver.pubkey());
    buffer::ensure_funded(
        &mut svm,
        &params.program_id,
        &params.payer,
        &buy_mint(&intent),
        PROCEEDS,
    );
    let staged = StagedOrder {
        intent: intent.clone(),
        pulls: vec![Pull {
            destination: recipient,
            amount: FUNDS,
        }],
        amount_out: PROCEEDS,
    };
    let instructions =
        build_staged_settlement(&params.program_id, &solver.pubkey(), &[staged], vec![], &[]);

    let result = send(&mut svm, &solver, &instructions);
    assert_instruction_error(result, SettlementError::SellTokenOwnerMismatch);

    assert_eq!(
        token::balance(&svm, &victim_account),
        FUNDS,
        "the victim's account is left untouched"
    );
}
