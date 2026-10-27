"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { post } from "@/lib/api.ts";

export function SignOutButton({ label = "Sign out" }: { label?: string }) {
  const router = useRouter();
  const [busy, setBusy] = useState(false);

  async function signOut(): Promise<void> {
    setBusy(true);
    await post("/api/auth/sign-out", {});
    // Replace, not push: the dashboard must not be reachable with the back button
    // after signing out, even though the cookies are already gone.
    router.replace("/");
  }

  return (
    <button
      type="button"
      onClick={signOut}
      disabled={busy}
      className="text-base text-ink-soft underline decoration-ink/30 hover:text-ink disabled:text-ink-faint"
    >
      {busy ? "Signing out…" : label}
    </button>
  );
}
