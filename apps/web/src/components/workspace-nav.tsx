"use client";

import Link from "next/link";
import { usePathname } from "next/navigation";
import type { ReactNode } from "react";

/**
 * The workspace's own navigation, down the side.
 *
 * A console is somewhere people stay, so the navigation stays with them rather than
 * scrolling away at the top of the page. An item is hidden when the role cannot use
 * it, rather than shown and refused — being told what you may not do, repeatedly, is
 * worse than not being offered it.
 */

/**
 * Icons drawn here rather than pulled from a set.
 *
 * Five glyphs at one stroke weight, sized to the type beside them. A set would bring
 * a thousand more and a second drawing style for the sake of these.
 */
function Glyph({ children }: { children: ReactNode }) {
  return (
    <svg
      viewBox="0 0 16 16"
      aria-hidden="true"
      className="size-4 shrink-0"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      {children}
    </svg>
  );
}

const ICONS: Record<string, ReactNode> = {
  projects: (
    <Glyph>
      <rect x="2" y="2" width="5" height="5" rx="1" />
      <rect x="9" y="2" width="5" height="5" rx="1" />
      <rect x="2" y="9" width="5" height="5" rx="1" />
      <rect x="9" y="9" width="5" height="5" rx="1" />
    </Glyph>
  ),
  deployments: (
    <Glyph>
      <path d="M8 1.6 14 5v6l-6 3.4L2 11V5z" />
      <path d="M2 5l6 3.4L14 5" />
      <path d="M8 8.4v6" />
    </Glyph>
  ),
  billing: (
    <Glyph>
      <rect x="1.8" y="3.6" width="12.4" height="8.8" rx="1.6" />
      <path d="M1.8 6.8h12.4" />
      <path d="M4.4 10.2h2.4" />
    </Glyph>
  ),
  usage: (
    <Glyph>
      <path d="M2 13.2h12" />
      <path d="M4 13V9" />
      <path d="M7.3 13V5" />
      <path d="M10.7 13v-3" />
      <path d="M14 13V7" />
    </Glyph>
  ),
  team: (
    <Glyph>
      <circle cx="6" cy="5.4" r="2.4" />
      <path d="M1.8 13.6c.5-2.2 2.2-3.5 4.2-3.5s3.7 1.3 4.2 3.5" />
      <path d="M11 3.3a2.4 2.4 0 0 1 0 4.5" />
      <path d="M12.1 10.5c1 .5 1.8 1.6 2.1 3.1" />
    </Glyph>
  ),
  settings: (
    <Glyph>
      <circle cx="8" cy="8" r="2.1" />
      <path d="M8 1.5v1.8M8 12.7v1.8M14.5 8h-1.8M3.3 8H1.5M12.6 3.4l-1.3 1.3M4.7 11.3l-1.3 1.3M12.6 12.6l-1.3-1.3M4.7 4.7 3.4 3.4" />
    </Glyph>
  ),
};

export function WorkspaceNav({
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

  const items = [
    { href: `/${slug}`, label: "Projects", icon: "projects", show: true, exact: true },
    {
      href: `/${slug}/deployments`,
      label: "Deployments",
      icon: "deployments",
      show: true,
      exact: false,
    },
    { href: `/${slug}/usage`, label: "Usage", icon: "usage", show: showUsage, exact: false },
    {
      href: `/${slug}/billing`,
      label: "Billing",
      icon: "billing",
      show: showUsage,
      exact: false,
    },
    { href: `/${slug}/team`, label: "Team", icon: "team", show: showTeam, exact: false },
    {
      href: `/${slug}/settings`,
      label: "Settings",
      icon: "settings",
      show: showSettings,
      exact: false,
    },
  ].filter((item) => item.show);

  return (
    <nav className="side-nav" aria-label="Workspace">
      {items.map((item) => {
        // Projects owns the workspace root, so it matches exactly; everything else
        // stays lit while you are inside one of its pages.
        const current = item.exact
          ? pathname === item.href
          : pathname.startsWith(item.href);

        return (
          <Link
            key={item.href}
            href={item.href}
            aria-current={current ? "page" : undefined}
            className="side-nav__item"
          >
            {ICONS[item.icon]}
            <span>{item.label}</span>
          </Link>
        );
      })}
    </nav>
  );
}
