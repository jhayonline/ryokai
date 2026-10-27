"use client";

import { useState } from "react";
import { post } from "@/lib/api.ts";

export function ResendVerification() {
  const [state, setState] = useState<"idle" | "sending" | "sent">("idle");

  if (state === "sent") {
    return <span className="text-base text-ink-soft">Sent. Check your inbox.</span>;
  }

  return (
    <button
      type="button"
      disabled={state === "sending"}
      onClick={async () => {
        setState("sending");
        await post("/api/auth/resend-verification");
        setState("sent");
      }}
      className="text-base text-ink underline decoration-ink/40 hover:decoration-cedi disabled:text-ink-faint"
    >
      {state === "sending" ? "Sending…" : "Send the link again"}
    </button>
  );
}
