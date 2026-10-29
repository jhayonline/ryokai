"use client";

import { useState } from "react";
import { post } from "@/lib/api.ts";

export interface ChannelOption {
  readonly value: string;
  readonly label: string;
  readonly detail: string;
  readonly needsPhone: boolean;
}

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
export function TopUpForm({
  workspace,
  channels,
}: {
  workspace: string;
  channels: readonly ChannelOption[];
}) {
  const [amount, setAmount] = useState(2000n);
  const [channel, setChannel] = useState<string>(channels[0]?.value ?? "card");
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

  const chosen = channels.find((option) => option.value === channel);
  const needsPhone = chosen?.needsPhone === true;

  // Money on a phone, and money in a bank. Split because they are different
  // decisions: one needs the number you hold the money on, the other sends you to a
  // page to type a card into.
  const onPhone = channels.filter((option) => option.needsPhone);
  const elsewhere = channels.filter((option) => !option.needsPhone);

  if (state === "pending") {
    return (
      <div className="plate bg-paper p-5">
        <p className="flex items-center gap-2 text-[0.9375rem] font-semibold">
          <span className="pip animate-pulse bg-work" aria-hidden="true" />
          Waiting for your confirmation
        </p>
        <p className="mt-2 max-w-[48ch] text-[0.9375rem] leading-relaxed text-ink-soft">
          {needsPhone
            ? "Approve the prompt on your phone. It can take up to a minute."
            : "Finish the payment in the window that opened."}{" "}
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

      <fieldset className="mt-5 border-0 p-0">
        <legend className="text-[0.9375rem] font-semibold">Pay with</legend>

        {onPhone.length > 0 && (
          <>
            <p className="mt-2 text-[0.8125rem] text-ink-faint">Mobile money</p>
            <div className="mt-1.5 grid gap-1.5">
              {onPhone.map((option) => (
                <Method
                  key={option.value}
                  option={option}
                  chosen={channel === option.value}
                  onChoose={setChannel}
                />
              ))}
            </div>
          </>
        )}

        {elsewhere.length > 0 && (
          <>
            <p className="mt-4 text-[0.8125rem] text-ink-faint">From a bank</p>
            <div className="mt-1.5 grid gap-1.5">
              {elsewhere.map((option) => (
                <Method
                  key={option.value}
                  option={option}
                  chosen={channel === option.value}
                  onChoose={setChannel}
                />
              ))}
            </div>
          </>
        )}
      </fieldset>

      {needsPhone && (
        <label className="mt-4 block">
          <span className="block text-[0.9375rem] font-medium">
            Number to charge
          </span>
          <input
            value={phone}
            onChange={(event) => setPhone(event.target.value)}
            inputMode="numeric"
            placeholder="0241234567"
            className="control mt-1.5 w-full"
          />
        </label>
      )}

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
        {needsPhone
          ? "Your network charges a transfer fee on top of this."
          : "Your bank may charge a fee on top of this."}{" "}
        The amount above is what reaches your Ryokai balance.
      </p>
    </form>
  );
}

/**
 * One way to pay.
 *
 * A row with its own explanation rather than an option in a select. A select hides
 * every choice but one behind a click, and the whole point here is that somebody who
 * keeps their money in a bank can see at a glance that they are catered for.
 */
function Method({
  option,
  chosen,
  onChoose,
}: {
  option: ChannelOption;
  chosen: boolean;
  onChoose: (value: string) => void;
}) {
  return (
    <button
      type="button"
      onClick={() => onChoose(option.value)}
      aria-pressed={chosen}
      className={`flex items-center gap-3 rounded-lg border px-3 py-2.5 text-left transition-colors ${
        chosen ? "border-ink bg-paper-sunk" : "border-rule hover:border-ink-faint"
      }`}
    >
      <span
        aria-hidden="true"
        className={`grid size-4 shrink-0 place-items-center rounded-full border ${
          chosen ? "border-cedi" : "border-rule"
        }`}
      >
        {chosen && <span className="size-2 rounded-full bg-cedi" />}
      </span>
      <span className="min-w-0">
        <span className="block text-[0.9375rem]">{option.label}</span>
        <span className="block text-[0.8125rem] text-ink-faint">{option.detail}</span>
      </span>
    </button>
  );
}
