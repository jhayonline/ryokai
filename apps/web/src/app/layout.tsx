import type { Metadata, Viewport } from "next";
import { Archivo, Bodoni_Moda } from "next/font/google";
import type { ReactNode } from "react";
import "./globals.css";

/*
 * Two families, far apart on purpose. Bodoni carries the engraved, printed-money
 * personality and appears only at display sizes, where its thin strokes survive.
 * Archivo is the working face: utilitarian, slightly condensed, good figures.
 */
const bodoni = Bodoni_Moda({
  subsets: ["latin"],
  variable: "--font-bodoni",
  display: "swap",
  weight: ["400", "500", "600"],
});

const archivo = Archivo({
  subsets: ["latin"],
  variable: "--font-archivo",
  display: "swap",
});

export const metadata: Metadata = {
  title: {
    default: "Ryokai — hosting, in cedis",
    template: "%s · Ryokai",
  },
  description:
    "Deploy from GitHub in one step. Idle apps sleep and cost nothing to run. Priced in cedis and paid from mobile money.",
};

export const viewport: Viewport = {
  width: "device-width",
  initialScale: 1,
  themeColor: "#dfe4e0",
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en" className={`${bodoni.variable} ${archivo.variable}`}>
      <body>{children}</body>
    </html>
  );
}
