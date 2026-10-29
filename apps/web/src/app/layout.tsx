import type { Metadata, Viewport } from "next";
import { JetBrains_Mono, Plus_Jakarta_Sans } from "next/font/google";
import type { ReactNode } from "react";
import "./globals.css";

/*
 * Two families with clearly separate jobs.
 *
 * Plus Jakarta Sans does everything structural. It is geometric enough to hold a
 * headline at seventy-two pixels without looking like a system font, and humanist
 * enough to read at fourteen — and its figures are even-width, which matters on a
 * page that is mostly money.
 *
 * JetBrains Mono appears only inside the product: release lines, log output, commit
 * hashes, the figures on a meter. Monospace as a decorative label for small text is a
 * tic; monospace where the thing genuinely is machine output is just correct.
 */
const sans = Plus_Jakarta_Sans({
  subsets: ["latin"],
  variable: "--font-plus-jakarta",
  display: "swap",
});

const mono = JetBrains_Mono({
  subsets: ["latin"],
  variable: "--font-jetbrains",
  display: "swap",
  weight: ["400", "500"],
});

export const metadata: Metadata = {
  title: {
    default: "Ryokai — deploy from GitHub, billed in cedis",
    template: "%s · Ryokai",
  },
  description:
    "Ryokai builds your repository, runs it close to your users in Accra, and stops charging for compute the moment it goes idle. Paid in cedis, from mobile money or your bank.",
};

export const viewport: Viewport = {
  width: "device-width",
  initialScale: 1,
  themeColor: "#ffffff",
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en" className={`${sans.variable} ${mono.variable}`}>
      <body>{children}</body>
    </html>
  );
}
