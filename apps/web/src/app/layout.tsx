import type { Metadata, Viewport } from "next";
import { Archivo, Inter, JetBrains_Mono } from "next/font/google";
import type { ReactNode } from "react";
import "./globals.css";

/*
 * Three families, each with a job nobody else can do.
 *
 * Archivo is the voice. It is a grotesque with flat terminals and a wide, confident
 * black weight, which is the only way a headline survives being set at ninety pixels
 * across a dark page: lighter faces go spindly, condensed ones go shouty. It appears
 * nowhere below 24px.
 *
 * Inter carries running prose. It was drawn for screens, its figures line up, and at
 * sixteen pixels against Archivo's black it reads as the quiet half of a conversation
 * rather than a different brand.
 *
 * JetBrains Mono is the instrument panel. Region codes, build traces, field labels,
 * the word MENU, the lowercase half of the hero headline — anything the machine
 * knows rather than the marketing department. Monospace used as decoration is a tic;
 * monospace used where the content genuinely is machine output is just correct.
 */
const display = Archivo({
  subsets: ["latin"],
  variable: "--font-archivo",
  display: "swap",
  weight: ["600", "700", "800", "900"],
});

const sans = Inter({
  subsets: ["latin"],
  variable: "--font-inter",
  display: "swap",
});

const mono = JetBrains_Mono({
  subsets: ["latin"],
  variable: "--font-jetbrains",
  display: "swap",
  weight: ["400", "500", "700"],
});

export const metadata: Metadata = {
  title: {
    default: "Ryokai — where your code finds its region",
    template: "%s · Ryokai",
  },
  description:
    "Ryokai builds your repository, runs it close to your users in Accra, and stops charging for compute the moment it goes idle. Paid in cedis, from mobile money or your bank.",
};

export const viewport: Viewport = {
  width: "device-width",
  initialScale: 1,
  themeColor: "#121214",
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html
      lang="en"
      className={`${display.variable} ${sans.variable} ${mono.variable}`}
    >
      <body>{children}</body>
    </html>
  );
}
