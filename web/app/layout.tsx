import type { Metadata, Viewport } from "next";
import type { ReactNode } from "react";
import { Inter_Tight, Instrument_Serif, JetBrains_Mono } from "next/font/google";
import Nav from "../components/Nav";
import Footer from "../components/Footer";
import BirdCursor from "../components/BirdCursor";
import { getStatus } from "../lib/status";
import "./globals.css";

const sans = Inter_Tight({ subsets: ["latin"], weight: ["400", "500", "600", "700"], variable: "--font-inter-tight", display: "swap" });
const serif = Instrument_Serif({ subsets: ["latin"], weight: "400", style: ["normal", "italic"], variable: "--font-instrument-serif", display: "swap" });
const mono = JetBrains_Mono({ subsets: ["latin"], weight: ["400", "500"], variable: "--font-jetbrains-mono", display: "swap" });

export const metadata: Metadata = {
  title: { default: "Tessryn — native apps in Rust, built for agents", template: "%s · Tessryn" },
  description: "Tessryn is an open-source, agent-native Rust framework for native Android and iOS apps. In development.",
  icons: { icon: "/tessryn-bird.svg" },
};

export const viewport: Viewport = { themeColor: "#071315" };

export default function RootLayout({ children }: { children: ReactNode }) {
  const status = getStatus();
  return (
    <html lang="en" className={`${sans.variable} ${serif.variable} ${mono.variable}`}>
      {/* Browser extensions such as Grammarly add attributes to <body> before React hydrates. */}
      <body suppressHydrationWarning>
        <a className="absolute -top-20 left-4 z-[100] rounded-lg bg-paper px-4 py-2 text-ink focus:top-2" href="#content">Skip to content</a>
        <Nav phase={status.current.version} />
        <main id="content">{children}</main>
        <Footer />
        <BirdCursor />
      </body>
    </html>
  );
}
