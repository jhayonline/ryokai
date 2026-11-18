/**
 * The wallet, as a customer sees it.
 *
 * Reads only, with one exception: starting a payment, which creates a pending attempt
 * and hands the customer to the provider. Nothing here credits anything — the
 * application's database role cannot write the ledger or move a balance, so the worst
 * a bug in this file can do is start a charge that never settles.
 */

import { randomBytes } from "node:crypto";
import type { BudgetAction, PaymentChannel } from "@ryokai/contracts";
import { withScope } from "./db.ts";
import { cedis } from "@/lib/money.ts";
import { paymentProvider } from "./payments/index.ts";

/** A millionth of a pesewa, which is what the meter accrues in. */
const MICROPESEWAS_PER_PESEWA = 1_000_000n;

export interface WalletView {
  readonly id: string;
  readonly balancePesewas: bigint;
  /** Accrued usage not yet turned into a debit. */
  readonly unsettledMicropesewas: bigint;
  readonly lowBalanceThresholdPesewas: bigint;
  readonly suspended: boolean;
  readonly reconciledAt: Date | null;
}

export interface LedgerRow {
  readonly id: string;
  readonly kind: string;
  readonly amountPesewas: bigint;
  readonly balanceAfterPesewas: bigint;
  readonly reason: string | null;
  readonly periodStart: Date | null;
  readonly periodEnd: Date | null;
  readonly createdAt: Date;
}

export interface TopUpRow {
  readonly id: string;
  readonly channel: PaymentChannel;
  readonly status: string;
  readonly amountPesewas: bigint;
  readonly feePesewas: bigint;
  readonly accountHint: string | null;
  readonly failureReason: string | null;
  readonly createdAt: Date;
}

export interface BudgetView {
  readonly limitPesewas: bigint;
  readonly action: BudgetAction;
  readonly triggeredAt: Date | null;
}

function toBigInt(value: string | number | null): bigint {
  if (value === null) return 0n;
  return BigInt(String(value).split(".")[0] ?? "0");
}

/**
 * What the customer owes right now.
 *
 * The live figure is the balance minus what has accrued and not yet been settled,
 * which is both honest and cheap: a balance that ignored the last few minutes of
 * running would read higher than the money actually available.
 */
export function available(wallet: WalletView): bigint {
  return (
    wallet.balancePesewas - wallet.unsettledMicropesewas / MICROPESEWAS_PER_PESEWA
  );
}

export async function walletFor(
  workspaceId: string,
  userId: string,
): Promise<WalletView | null> {
  const [row] = await withScope({ workspaceId, userId }, (tx) =>
    tx<
      {
        id: string;
        balancePesewas: string;
        unsettledMicropesewas: string;
        lowBalanceThresholdPesewas: string;
        suspendedAt: Date | null;
        balanceReconciledAt: Date | null;
      }[]
    >`
      SELECT id, balance_pesewas, unsettled_micropesewas,
             low_balance_threshold_pesewas, suspended_at, balance_reconciled_at
      FROM wallets
      WHERE workspace_id = ${workspaceId}
    `,
  );

  if (row === undefined) return null;

  return {
    id: row.id,
    balancePesewas: toBigInt(row.balancePesewas),
    unsettledMicropesewas: toBigInt(row.unsettledMicropesewas),
    lowBalanceThresholdPesewas: toBigInt(row.lowBalanceThresholdPesewas),
    suspended: row.suspendedAt !== null,
    reconciledAt: row.balanceReconciledAt,
  };
}

export async function ledgerFor(
  workspaceId: string,
  userId: string,
  limit = 50,
): Promise<LedgerRow[]> {
  const rows = await withScope({ workspaceId, userId }, (tx) =>
    tx<
      {
        id: string;
        kind: string;
        amountPesewas: string;
        balanceAfterPesewas: string;
        reason: string | null;
        periodStart: Date | null;
        periodEnd: Date | null;
        createdAt: Date;
      }[]
    >`
      SELECT id, kind::text AS kind, amount_pesewas, balance_after_pesewas,
             reason, period_start, period_end, created_at
      FROM ledger_entries
      ORDER BY created_at DESC, id DESC
      LIMIT ${limit}
    `,
  );

  return rows.map((row) => ({
    id: row.id,
    kind: row.kind,
    amountPesewas: toBigInt(row.amountPesewas),
    balanceAfterPesewas: toBigInt(row.balanceAfterPesewas),
    reason: row.reason,
    periodStart: row.periodStart,
    periodEnd: row.periodEnd,
    createdAt: row.createdAt,
  }));
}

export async function topUpsFor(
  workspaceId: string,
  userId: string,
  limit = 10,
): Promise<TopUpRow[]> {
  const rows = await withScope({ workspaceId, userId }, (tx) =>
    tx<
      {
        id: string;
        channel: PaymentChannel;
        status: string;
        amountPesewas: string;
        feePesewas: string;
        accountHint: string | null;
        failureReason: string | null;
        createdAt: Date;
      }[]
    >`
      SELECT id, channel::text AS channel, status::text AS status,
             amount_pesewas, fee_pesewas, account_hint, failure_reason, created_at
      FROM top_ups
      ORDER BY created_at DESC
      LIMIT ${limit}
    `,
  );

  return rows.map((row) => ({
    id: row.id,
    channel: row.channel,
    status: row.status,
    amountPesewas: toBigInt(row.amountPesewas),
    feePesewas: toBigInt(row.feePesewas),
    accountHint: row.accountHint,
    failureReason: row.failureReason,
    createdAt: row.createdAt,
  }));
}

export async function budgetFor(
  workspaceId: string,
  userId: string,
): Promise<BudgetView | null> {
  const [row] = await withScope({ workspaceId, userId }, (tx) =>
    tx<{ limitPesewas: string; action: BudgetAction; triggeredAt: Date | null }[]>`
      SELECT limit_pesewas, action::text AS action, triggered_at
      FROM budget_rules
      WHERE workspace_id = ${workspaceId}
    `,
  );

  if (row === undefined) return null;

  return {
    limitPesewas: toBigInt(row.limitPesewas),
    action: row.action,
    triggeredAt: row.triggeredAt,
  };
}

export async function setBudget(
  workspaceId: string,
  userId: string,
  limitPesewas: bigint,
  action: BudgetAction,
): Promise<void> {
  await withScope({ workspaceId, userId }, async (tx) => {
    // triggered_at is cleared on every change: a limit that was reached under the old
    // figure should not keep an environment stopped under a new, higher one.
    await tx`
      INSERT INTO budget_rules (workspace_id, limit_pesewas, action)
      VALUES (${workspaceId}, ${limitPesewas.toString()}, ${action}::budget_action)
      ON CONFLICT (workspace_id) DO UPDATE
      SET limit_pesewas = excluded.limit_pesewas,
          action = excluded.action,
          triggered_at = NULL,
          updated_at = now()
    `;
  });
}

export async function setLowBalanceThreshold(
  workspaceId: string,
  userId: string,
  thresholdPesewas: bigint,
): Promise<void> {
  await withScope({ workspaceId, userId }, async (tx) => {
    await tx`
      UPDATE wallets
      SET low_balance_threshold_pesewas = ${thresholdPesewas.toString()}, updated_at = now()
      WHERE workspace_id = ${workspaceId}
    `;
  });
}

/**
 * The address the provider should send a receipt to.
 *
 * Read here rather than carried on the session: a session is minted once and an
 * email can change, and a receipt going to the old one is a support conversation.
 */
export async function payerEmail(userId: string): Promise<string> {
  const [row] = await withScope({ userId }, (tx) =>
    tx<{ email: string }[]>`SELECT email FROM users WHERE id = ${userId}`,
  );

  if (row === undefined) throw new Error("No such user.");
  return row.email;
}

export interface StartedTopUp {
  readonly reference: string;
  readonly redirectUrl: string | null;
  readonly amount: string;
}

/**
 * Begins a payment.
 *
 * Records the attempt before speaking to the provider, so a delivery that arrives
 * before this function returns — which mobile money genuinely does — finds something
 * to settle rather than being filed as a payment for nothing.
 *
 * The wallet is credited by the treasury when a verified webhook confirms it, and not
 * before. Crediting optimistically would be a hole: a prepaid product that adds money
 * on the customer's say-so can be drained by anyone willing to abandon a charge.
 */
export async function startTopUp(
  workspaceId: string,
  userId: string,
  options: {
    amountPesewas: bigint;
    channel: PaymentChannel;
    email: string;
    phone?: string | undefined;
    callbackUrl: string;
  },
): Promise<StartedTopUp> {
  const provider = paymentProvider();
  const reference = `ryokai-${randomBytes(12).toString("hex")}`;

  const [wallet] = await withScope({ workspaceId, userId }, (tx) =>
    tx<{ id: string }[]>`SELECT id FROM wallets WHERE workspace_id = ${workspaceId}`,
  );

  if (wallet === undefined) {
    throw new Error("This workspace has no wallet.");
  }

  await withScope({ workspaceId, userId }, async (tx) => {
    await tx`
      INSERT INTO top_ups (
        workspace_id, wallet_id, provider, provider_reference, channel,
        amount_pesewas, initiated_by_user_id
      )
      VALUES (
        ${workspaceId}, ${wallet.id}, ${provider.name}, ${reference},
        ${options.channel}::payment_channel, ${options.amountPesewas.toString()}, ${userId}
      )
    `;
  });

  const started = await provider.start({
    reference,
    amountPesewas: options.amountPesewas,
    channel: options.channel,
    email: options.email,
    phone: options.phone,
    callbackUrl: options.callbackUrl,
  });

  return {
    reference: started.reference,
    redirectUrl: started.redirectUrl,
    amount: cedis(options.amountPesewas * MICROPESEWAS_PER_PESEWA),
  };
}
