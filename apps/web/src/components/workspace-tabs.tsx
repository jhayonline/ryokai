"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";

/**
 * The workspace's own navigation.
 *
 * A tab is hidden when the role cannot use it, rather than shown and refused. Being
 * told what you may not do, repeatedly, is worse than not being offered it.
 */
export function WorkspaceTabs({
  slug,
  showTeam,
  showSettings,
  showUsage,
}: {
  slug: string;
  showTeam: boolean;
  showSettings: boolean;
  showUsage: boolean;
}) {
  const pathname = usePathname();

  const tabs = [
    { href: `/${slug}`, label: "Projects", show: true },
    { href: `/${slug}/deployments`, label: "Deployments", show: true },
    { href: `/${slug}/usage`, label: "Usage", show: showUsage },
    { href: `/${slug}/team`, label: "Team", show: showTeam },
    { href: `/${slug}/settings`, label: "Settings", show: showSettings },
  ].filter((tab) => tab.show);

  return (
    <nav className="flex gap-6">
      {tabs.map((tab) => {
        const current = pathname === tab.href;

        return (
          <Link
            key={tab.href}
            href={tab.href}
            aria-current={current ? "page" : undefined}
            className={`-mb-px border-b-2 pb-3 text-base ${
              current ? "border-cedi text-ink" : "border-transparent text-ink-soft hover:text-ink"
            }`}
          >
            {tab.label}
          </Link>
        );
      })}
    </nav>
  );
}
