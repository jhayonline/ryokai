import { ConsolePage } from "@/components/console-page.tsx";
import { TopUpForm } from "@/components/top-up-form.tsx";
import { paymentProvider } from "@/server/payments/index.ts";
import { cedis } from "@/lib/money.ts";
import { timeAgo } from "@/lib/when.ts";
import { allows, requireWorkspace } from "@/server/page-auth.ts";
import { available, budgetFor, ledgerFor, topUpsFor, walletFor } from "@/server/wallet.ts";

export const metadata = { title: "Billing" };

/** A pesewa is a hundredth of a cedi; cedis() works in micropesewas. */
const MICRO = 1_000_000n;

const KIND_LABELS: Record<string, string> = {
  topup: "Top-up",
  usage_debit: "Usage",
  adjustment: "Adjustment",
  refund: "Refund",
  reversal: "Reversal",
};

const STATUS_TONE: Record<string, string> = {
  succeeded: "text-cedi",
  pending: "text-work",
  failed: "text-fail",
  abandoned: "text-ink-faint",
};

export default async function BillingPage({
  params,
}: {
  params: Promise<{ workspace: string }>;
}) {
  const { workspace: slug } = await params;
  const { workspace, user } = await requireWorkspace(slug);

  if (!allows(workspace, "billing.view")) {
    return (
      <ConsolePage title="Billing" width="prose">
        <p className="text-base text-ink-soft">
          Your role cannot see this workspace&rsquo;s billing.
        </p>
      </ConsolePage>
    );
  }

  const wallet = await walletFor(workspace.id, user.userId);

  if (wallet === null) {
    return (
      <ConsolePage title="Billing" width="prose">
        <p className="text-base text-ink-soft">This workspace has no wallet yet.</p>
      </ConsolePage>
    );
  }

  const [ledger, topUps, budget] = await Promise.all([
    ledgerFor(workspace.id, user.userId),
    topUpsFor(workspace.id, user.userId),
    budgetFor(workspace.id, user.userId),
  ]);

  const spendable = available(wallet);
  const canManage = allows(workspace, "billing.manage");

  // Which of the two reasons stopped it. Saying "the balance is empty" to somebody
  // looking at ₵8.89 would read as a bug in the billing, which is the worst thing a
  // billing page can look like.
  const stoppedByLimit = wallet.suspended && budget?.triggeredAt != null;

  return (
    <ConsolePage
      title="Billing"
      meta={wallet.suspended ? "compute stopped" : undefined}
    >
      {wallet.suspended && (
          <div className="mb-6 rounded-xl border border-charge/30 bg-charge-wash p-4">
          <p className="text-[0.9375rem] font-semibold text-charge">
            {stoppedByLimit
              ? "Compute is stopped because you reached your spending limit"
              : "Compute is stopped while the balance is empty"}
          </p>
          <p className="mt-1 max-w-[62ch] text-[0.9375rem] leading-relaxed text-ink-soft">
            Your disks, databases, environment variables and images are all still here.
            Nothing has been deleted, and nothing will be for thirty days.{" "}
            {stoppedByLimit
              ? "Raising the limit starts everything again."
              : "Adding money starts everything again."}
          </p>
        </div>
      )}

      <div className="grid gap-6 lg:grid-cols-[1fr_22rem]">
        <div>
          <dl className="grid grid-cols-2 gap-px rounded-xl border border-rule bg-rule sm:grid-cols-3">
            <Figure label="Available" value={cedis(spendable * MICRO)} />
            <Figure
              label="Accrued, not yet billed"
              value={cedis(wallet.unsettledMicropesewas)}
              note="counted but under a pesewa"
            />
            <Figure
              label="Spending limit"
              value={budget === null ? "none" : cedis(budget.limitPesewas * MICRO)}
              note={
                budget === null
                  ? "nothing stops automatically"
                  : budget.action === "notify_and_stop"
                    ? "stops compute"
                    : "warns only"
              }
            />
          </dl>

          <section className="mt-8">
            <h2 className="text-[1.0625rem] font-semibold">Statement</h2>
            <p className="mt-1 max-w-[62ch] text-[0.9375rem] text-ink-soft">
              Every movement, newest first. Usage is settled in whole pesewas; what is
              left over is carried rather than rounded away.
            </p>

            {ledger.length === 0 ? (
              <p className="mt-4 text-[0.9375rem] text-ink-faint">
                Nothing has moved yet.
              </p>
            ) : (
              <div className="row-list mt-4">
                {ledger.map((entry) => (
                  <div key={entry.id} className="row">
                    <span className="min-w-0 flex-1">
                      <span className="block text-[0.9375rem]">
                        {KIND_LABELS[entry.kind] ?? entry.kind}
                      </span>
                      <span className="mt-0.5 block text-[0.8125rem] text-ink-faint">
                        {entry.reason ?? timeAgo(entry.createdAt)}
                      </span>
                    </span>
                    <span
                      className={`shrink-0 font-mono text-[0.9375rem] tabular-nums ${
                        entry.amountPesewas < 0n ? "text-ink" : "text-cedi"
                      }`}
                    >
                      {entry.amountPesewas > 0n ? "+" : "−"}
                      {cedis(
                        (entry.amountPesewas < 0n
                          ? -entry.amountPesewas
                          : entry.amountPesewas) * MICRO,
                      ).replace("₵", "₵")}
                    </span>
                    <span className="hidden shrink-0 font-mono text-[0.8125rem] tabular-nums text-ink-faint sm:block">
                      {cedis(entry.balanceAfterPesewas * MICRO)}
                    </span>
                  </div>
                ))}
              </div>
            )}
          </section>
        </div>

        <div>
          {canManage ? (
            <TopUpForm
              workspace={slug}
              channels={paymentProvider().channels().map((channel) => ({
                value: channel.value,
                label: channel.label,
                detail: channel.detail,
                needsPhone: channel.needsPhone,
              }))}
            />
          ) : (
            <div className="plate bg-paper p-5 text-[0.9375rem] text-ink-soft">
              Only an owner can add money to this wallet.
            </div>
          )}

          <section className="mt-6">
            <h2 className="text-[1.0625rem] font-semibold">Recent payments</h2>
            {topUps.length === 0 ? (
              <p className="mt-2 text-[0.9375rem] text-ink-faint">None yet.</p>
            ) : (
              <ul className="mt-3 space-y-2">
                {topUps.map((topUp) => (
                  <li
                    key={topUp.id}
                    className="flex items-baseline gap-3 border border-rule bg-paper-sunk px-3.5 py-2.5"
                  >
                    <span className="font-mono text-[0.9375rem] tabular-nums">
                      {cedis(topUp.amountPesewas * MICRO)}
                    </span>
                    <span className="truncate text-[0.8125rem] text-ink-faint">
                      {topUp.accountHint ?? topUp.channel.replace("_", " ")}
                    </span>
                    <span
                      className={`ml-auto shrink-0 text-[0.8125rem] ${
                        STATUS_TONE[topUp.status] ?? "text-ink-faint"
                      }`}
                    >
                      {topUp.status}
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </section>
        </div>
      </div>
    </ConsolePage>
  );
}

function Figure({
  label,
  value,
  note,
}: {
  label: string;
  value: string;
  note?: string;
}) {
  return (
    <div className="bg-paper p-4">
      <dt className="text-[0.8125rem] text-ink-soft">{label}</dt>
      <dd className="mt-0.5 font-mono text-xl tabular-nums text-ink">{value}</dd>
      {note !== undefined && (
        <dd className="mt-1 text-[0.8125rem] text-ink-faint">{note}</dd>
      )}
    </div>
  );
}
