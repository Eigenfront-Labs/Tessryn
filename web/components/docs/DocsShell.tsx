import Link from "next/link";
import type { ReactNode } from "react";
import { Toc, type TocItem } from "./DocsBits";
import { Wrap } from "../ui";

type NavItem = readonly [label: string, tag: string, href?: string];

/** The docs sidebar. Items without an href aren't written yet and point back to the docs home. */
const GROUPS: ReadonlyArray<readonly [title: string, items: ReadonlyArray<NavItem>]> = [
  ["Get started", [["Introduction", "", "/docs/"], ["Project status", "", "/roadmap/"]]],
  ["Concepts", [["Architecture", "", "/why/"], ["Composition", "proposed"], ["State and signals", "proposed"], ["Frame phases", "proposed"], ["Layout", "proposed"], ["Scene and rendering", "proposed"], ["Platform hosts", "proposed"]]],
  ["Agent tools", [["CLI and JSON", "proposed"], ["Component registry", "proposed"], ["Inspector", "proposed"], ["Verifier", "proposed"]]],
  ["Project", [["Roadmap status", "", "/roadmap/"], ["Contributing", "", "/community/"]]],
];

export const crumb = "font-mono text-xs font-medium tracking-[0.08em] text-rust-deep";

/** Section heading inside a docs article. */
export function H({ id, children }: { id: string; children: ReactNode }) {
  return <h2 id={id} className="mt-16 mb-3 scroll-mt-24 text-[30px] font-semibold tracking-[-0.03em]">{children}</h2>;
}

/** Small mono subheading inside a docs section. */
export function H3({ children }: { children: ReactNode }) {
  return <h3 className="mt-10 mb-3.5 font-mono text-[13px] font-medium uppercase tracking-[0.1em] text-rust-deep">{children}</h3>;
}

export function P({ children }: { children: ReactNode }) {
  return <p className="mt-3 text-[17px] leading-[1.7] text-paper-text">{children}</p>;
}

interface DocsShellProps {
  /** Sidebar label of the current page. */
  current: string;
  toc: ReadonlyArray<TocItem>;
  /** Path under web/ for the "Edit on GitHub" link. */
  source: string;
  /** Max width of the article column, in px. */
  width?: number;
  children: ReactNode;
}

/** Sidebar, article column and "On this page" rail shared by every docs page. */
export default function DocsShell({ current, toc, source, width = 760, children }: DocsShellProps) {
  return (
    <div className="paper bg-paper text-teal [color-scheme:light]">
      <Wrap className="flex max-w-[1440px] flex-wrap gap-12">
        <aside className="max-w-[260px] flex-[1_1_220px] pt-8 pb-16">
          <label htmlFor="docs-search" className={`${crumb} mx-3 text-paper-muted`}>SEARCH THE DOCS</label>
          <div className="mt-2 flex h-11 items-center gap-2 rounded-xl border border-paper-line bg-paper-2 px-3.5">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#5B6F6E" strokeWidth="2" strokeLinecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="M20 20l-3.5-3.5" /></svg>
            <input id="docs-search" type="search" placeholder="Components, phases…" className="min-w-0 flex-1 bg-transparent text-[15px] text-teal outline-none" />
            <kbd className="rounded-md border border-paper-line px-1.5 py-0.5 font-mono text-[11px] text-paper-muted">⌘K</kbd>
          </div>
          <nav aria-label="Documentation">
            {GROUPS.map(([title, items]) => (
              <div key={title}>
                <p className="mx-3 mt-6 mb-1.5 font-mono text-[11px] uppercase tracking-[0.1em] text-rust-deep">{title}</p>
                {items.map(([label, tag, href]) => (
                  <Link
                    key={label}
                    href={href ?? "/docs/"}
                    aria-current={label === current ? "page" : undefined}
                    className="flex min-h-9 items-center gap-2 rounded-[10px] px-3 text-[15px] text-[#3e5558] no-underline hover:bg-sand hover:text-teal aria-[current=page]:bg-teal aria-[current=page]:text-paper"
                  >
                    {label}
                    {tag && <small className="ml-auto font-mono text-[10px] opacity-70">{tag}</small>}
                  </Link>
                ))}
              </div>
            ))}
          </nav>
        </aside>

        <article className="min-w-0 flex-[999_1_560px] pt-12 pb-30" style={{ maxWidth: width }}>
          {children}
        </article>

        <aside className="hidden flex-[0_0_200px] py-14 xl:block">
          <div className="sticky top-26">
            <p className={`${crumb} mb-3 text-paper-muted`}>ON THIS PAGE</p>
            <Toc items={toc} />
            <a href={`https://github.com/Eigenfront-Labs/Tessryn/tree/main/web/${source}`} className="mt-7 inline-block text-sm font-semibold">Edit on GitHub</a>
          </div>
        </aside>
      </Wrap>
    </div>
  );
}
