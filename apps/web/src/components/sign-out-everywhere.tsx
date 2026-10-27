"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { post } from "@/lib/api.ts";

export function SignOutEverywhere() {
  const router = useRouter();
  const [state, setState] = useState<"idle" | "confirming" | "working">("idle");

  if (state === "idle") {
    return (
      <button
        type="button"
        onClick={() => setState("confirming")}
        className="border border-ink px-5 py-2.5 text-base transition-colors hover:bg-ink hover:text-paper-bright"
      >
        Sign out everywhere
      </button>
    );
  }

  return (
    <div className="border-l-2 border-gold pl-4">
      <p className="max-w-[56ch] text-base leading-relaxed">
        This ends every session on every device, including this one. Use it if you think
        someone else has access.
      </p>
      <div className="mt-4 flex items-center gap-4">
        <button
          type="button"
          disabled={state === "working"}
          onClick={async () => {
            setState("working");
            await post("/api/auth/sign-out", { everywhere: true });
            router.replace("/");
          }}
          className="border border-charge bg-charge px-5 py-2.5 text-base text-paper-bright disabled:opacity-70"
        >
          {state === "working" ? "Signing out…" : "Sign out everywhere"}
        </button>
        <button
          type="button"
          onClick={() => setState("idle")}
          className="text-base text-ink-soft underline decoration-ink/30 hover:text-ink"
        >
          Keep me signed in
        </button>
      </div>
    </div>
  );
}
