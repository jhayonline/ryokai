"use client";

import { useState } from "react";
import { post } from "@/lib/api.ts";

const CHANNELS = [
  { value: "mtn_momo", label: "MTN MoMo" },
  { value: "telecel_cash", label: "Telecel Cash" },
  { value: "at_money", label: "AT Money" },
  { value: "card", label: "Card" },
] as const;

/** Round figures, in pesewas. What people actually top up. */
const AMOUNTS = [1000n, 2000n, 5000n, 10000n];

/**
 * Adding money.
 *
 * The pending state is the one that matters. Mobile money confirmation takes tens of
 * seconds, and the customer is often standing there because their environment is
 * suspended — so this shows a genuine pending state rather than crediting
 * optimistically. Optimistic credit on a prepaid product is a hole: anyone willing to
 * abandon a charge can spend money that never arrived.
 */
export function TopUpForm({ workspace }: { workspace: string }) {
  const [amount, setAmount] = useState(2000n);
  const [channel, setChannel] = useState<string>("mtn_momo");
  const [phone, setPhone] = useState("");
  const [state, setState] = useState<"idle" | "starting" | "pending">("idle");
  const [problem, setProblem] = useState<string | null>(null);

  async function begin(event: React.FormEvent) {
    event.preventDefault();
    setProblem(null);
    setState("starting");

    const result = await post<{ redirectUrl: string | null }>(
      `/api/workspaces/${workspace}/top-ups`,
      {
        amountPesewas: amount.toString(),
        channel,
        ...(channel === "card" ? {} : { phone }),
      },
    );

    if (!result.ok) {
      setProblem(result.error.message);
      setState("idle");
      return;
    }

    const redirect = result.data.redirectUrl;

    // A real provider sends the customer to its own page. The sandbox has none, and
    // says so in the URL rather than pretending.
    if (redirect !== null && !redirect.includes("pending=1")) {
      window.location.href = redirect;
      return;
    }

    setState("pending");
  }

  if (state === "pending") {
    return (
      <div className="plate bg-paper p-5">
        <p className="flex items-center gap-2 text-[0.9375rem] font-semibold">
          <span className="pip animate-pulse bg-work" aria-hidden="true" />
          Waiting for your confirmation
        </p>
        <p className="mt-2 max-w-[48ch] text-[0.9375rem] leading-relaxed text-ink-soft">
          {channel === "card"
            ? "Finish the payment in the window that opened."
            : "Approve the prompt on your phone. It can take up to a minute."}{" "}
          Your balance updates here when the payment clears — you do not need to stay
          on this page.
        </p>
        <button
          type="button"
          onClick={() => window.location.reload()}
          className="btn btn--ghost mt-4 h-9"
        >
          Check again
        </button>
      </div>
    );
  }

  return (
    <form onSubmit={begin} className="plate bg-paper p-5">
      <fieldset className="border-0 p-0">
        <legend className="text-[0.9375rem] font-semibold">Add money</legend>

        <div className="mt-3 flex flex-wrap gap-2">
          {AMOUNTS.map((option) => (
            <button
              key={option.toString()}
              type="button"
              onClick={() => setAmount(option)}
              aria-pressed={amount === option}
              className={`h-9 rounded-lg border px-3 text-[0.9375rem] tabular-nums transition-colors ${
                amount === option
                  ? "border-ink bg-ink text-paper"
                  : "border-rule hover:border-ink-faint"
              }`}
            >
              ₵{(Number(option) / 100).toFixed(2)}
            </button>
          ))}
        </div>
      </fieldset>

      <div className="mt-4 grid gap-3 sm:grid-cols-2">
        <label className="block">
          <span className="block text-[0.9375rem] font-medium">Pay with</span>
          <select
            value={channel}
            onChange={(event) => setChannel(event.target.value)}
            className="control mt-1.5 w-full"
          >
            {CHANNELS.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
        </label>

        {channel !== "card" && (
          <label className="block">
            <span className="block text-[0.9375rem] font-medium">Mobile number</span>
            <input
              value={phone}
              onChange={(event) => setPhone(event.target.value)}
              inputMode="numeric"
              placeholder="0241234567"
              className="control mt-1.5 w-full"
            />
          </label>
        )}
      </div>

      {problem !== null && (
        <p
          role="alert"
          className="mt-4 rounded-lg border border-fail/30 bg-fail-wash px-3.5 py-2.5 text-[0.9375rem] text-fail"
        >
          {problem}
        </p>
      )}

      <button type="submit" disabled={state === "starting"} className="btn btn--solid mt-4">
        {state === "starting" ? "Starting…" : `Add ₵${(Number(amount) / 100).toFixed(2)}`}
      </button>

      <p className="mt-3 max-w-[52ch] text-[0.8125rem] leading-relaxed text-ink-faint">
        Your network charges a transfer fee on top of this. The amount above is what
        reaches your Ryokai balance.
      </p>
    </form>
  );
}
