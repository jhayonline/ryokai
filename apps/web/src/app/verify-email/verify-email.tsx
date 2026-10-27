"use client";

import Link from "next/link";
import { useEffect, useState } from "react";
import { post } from "@/lib/api.ts";

/**
 * Redeems the token on arrival.
 *
 * A link that needs a button pressed when it only has one possible outcome is a step
 * for nothing, so this does the work and reports what happened.
 */
export function VerifyEmail({ token }: { token: string }) {
  const [state, setState] = useState<"working" | "verified" | "invalid">("working");

  useEffect(() => {
    let abandoned = false;

    void post("/api/auth/verify-email", { token }).then((result) => {
      if (abandoned) return;
      setState(result.ok ? "verified" : "invalid");
    });

    return () => {
      abandoned = true;
    };
  }, [token]);

  if (state === "working") {
    return <p className="mt-6 text-base text-ink-soft">One moment.</p>;
  }

  if (state === "invalid") {
    return (
      <div className="mt-6">
        <p className="text-base leading-relaxed">
          That link has expired or has already been used. Sign in and ask for a new one from
          your dashboard.
        </p>
        <Link
          href="/sign-in"
          className="mt-6 inline-block border border-ink bg-ink px-5 py-2.5 text-base text-paper-bright transition-colors hover:border-cedi hover:bg-cedi"
        >
          Sign in
        </Link>
      </div>
    );
  }

  return (
    <div className="mt-6">
      <p className="text-base leading-relaxed">Your email address is verified.</p>
      <Link
        href="/dashboard"
        className="mt-6 inline-block border border-ink bg-ink px-5 py-2.5 text-base text-paper-bright transition-colors hover:border-cedi hover:bg-cedi"
      >
        Go to your dashboard
      </Link>
    </div>
  );
}
