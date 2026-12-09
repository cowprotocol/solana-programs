import { LiteSVM } from "litesvm";
import { beforeEach, describe, expect, it } from "vitest";
import { findStatePda, getCreateOrderInstructionAsync } from "../src/generated";
import {
  buildOrderIntent,
  fetchOrderAccount,
  initializeProgram,
  newSvm,
  sendInstruction,
} from "./fixtures";

describe("createSettlementOwnedOrder", () => {
  let svm: LiteSVM;

  beforeEach(() => {
    svm = newSvm();
  });

  it("resolves the order PDA and creates an order owned by the state PDA", async () => {
    // Put a settlement-owned-order authority on record so it can place the order.
    const { payer, settlementOwnedOrderAuthority } = await initializeProgram(svm);

    // A settlement-owned order must be owned by the state PDA.
    const [statePda] = await findStatePda();
    const intent = await buildOrderIntent({ owner: statePda });

    // The unified createOrder instruction: the authority signs in the owner
    // slot. orderPda is omitted on purpose: the codama resolver must derive it
    // from the intent, and `state` is derived by the async builder, just like
    // for a regular createOrder.
    const instruction = await getCreateOrderInstructionAsync({
      owner: settlementOwnedOrderAuthority,
      createdBy: payer,
      intent,
    });
    await sendInstruction(svm, payer, instruction, "createOrder");

    const {
      cancelled,
      amountWithdrawn,
      amountReceived,
      createdBy,
      intent: decodedIntent,
    } = await fetchOrderAccount(svm, intent);
    expect(decodedIntent).toEqual(intent);
    expect(createdBy).toBe(payer.address);
    expect(cancelled).toBe(false);
    expect(amountWithdrawn).toBe(0n);
    expect(amountReceived).toBe(0n);
  });
});
