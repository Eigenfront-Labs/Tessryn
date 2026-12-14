import type { Metadata } from "next";
import Link from "next/link";
import type { ReactNode } from "react";
import Bird from "../../components/Bird";
import { CodeBlock, type TocItem } from "../../components/docs/DocsBits";
import DocsShell, { crumb, H, P } from "../../components/docs/DocsShell";

export const metadata: Metadata = { title: "Getting started" };

const TOC: ReadonlyArray<TocItem> = [["install", "Install the toolchain"], ["check", "Check the workspace"], ["layout", "What's in the repository"], ["api", "A first component"], ["next", "Where to go next"]];

const INSTALL = "rustup toolchain install 1.100.1 --profile minimal --component rustfmt --component clippy";
const CHECK = "git clone https://github.com/Eigenfront-Labs/Tessryn\ncd Tessryn\ncargo +1.100.1 test --workspace --locked";
const LINT = "cargo fmt --all -- --check\ncargo clippy --workspace --all-targets -- -D warnings\ncargo doc --workspace --no-deps";

const K = ({ children }: { children: ReactNode }) => <span className="text-peach">{children}</span>;
const S = ({ children }: { children: ReactNode }) => <span className="text-[#9fd3d9]">{children}</span>;
const C = ({ children }: { children: ReactNode }) => <span className="text-muted-3">{children}</span>;

export default function Docs() {
  return (
    <DocsShell current="Introduction" toc={TOC} source="app/docs/page.tsx">
          <p className={crumb}>GET STARTED / INTRODUCTION</p>
          <h1 className="mt-3.5 text-[clamp(40px,5vw,60px)] font-semibold leading-[1.02] tracking-[-0.05em]">
            Getting started<br /><em className="font-serif font-normal tracking-[-0.02em] text-rust-paper">with Tessryn.</em>
          </h1>
          <p className="mt-5 text-xl leading-[1.7] text-paper-text">
            Tessryn is a Rust-first framework for native apps with a shared declarative UI, a GPU-drawn scene and tools that coding agents can rely on. This guide covers
            what you can run today and where the design is heading.
          </p>

          <div className="mt-7 flex items-start gap-4 rounded-[18px] bg-teal px-5.5 py-5 text-paper" role="note">
            <span className="flex-none rounded-lg bg-paper px-1.5 py-1 leading-none"><Bird width={48} palette="paper" /></span>
            <p className="text-base leading-relaxed text-[#e6eeeb]">
              Tessryn is pre-release. The workspace builds and tests, but there&apos;s no public API yet. APIs on these pages marked <strong className="text-peach">proposed</strong>{" "}
              are designs, not working code. <Link href="/roadmap/" className="text-peach! hover:text-peach-hi!">Current status</Link>
            </p>
          </div>

          <H id="install">Install the toolchain</H>
          <P>Tessryn pins Rust 1.100.1 with Rustfmt and Clippy, on the 2024 edition.</P>
          <CodeBlock copy={INSTALL}>{"rustup toolchain install 1.100.1 --profile minimal \\\n  --component rustfmt --component clippy"}</CodeBlock>

          <H id="check">Check the workspace</H>
          <P>From the repository root, run the tests with the locked dependency set.</P>
          <CodeBlock copy={CHECK}>{CHECK}</CodeBlock>
          <P>Contributors also run formatting, Clippy with warnings denied and the docs build before opening a pull request.</P>
          <CodeBlock copy={LINT}>{LINT}</CodeBlock>

          <H id="layout">What&apos;s in the repository</H>
          <CodeBlock>
            <K>Tessryn/</K>{"\n"}
            ├── Cargo.toml          <C># workspace, edition 2024</C>{"\n"}
            ├── crates/{"\n"}
            │   └── tessryn-core/   <C># platform-independent boundary</C>{"\n"}
            ├── docs/               <C># architecture guide</C>{"\n"}
            ├── status/roadmap.json <C># roadmap and gate status</C>{"\n"}
            └── web/                <C># this website</C>
          </CodeBlock>
          <P>Core crates forbid <code className="rounded-md bg-sand px-1.5 py-0.5 text-[15px]">unsafe</code> code. OS SDKs, GPU handles and developer tools stay outside the core.</P>

          <H id="api">A first component <span className="rounded-full bg-rust-paper px-2.5 py-1 align-middle font-mono text-xs font-medium tracking-[0.04em] text-paper">PROPOSED</span></H>
          <P>The planned API uses plain Rust functions, typed modifiers and owner-scoped signals. A macro-free API remains a supported escape hatch.</P>
          <CodeBlock>
            <K>fn</K> counter(cx: &amp;mut ComposeCx) {"{"}{"\n"}
            {"    "}<K>let</K> count = cx.remember(|| 0_u32);{"\n"}
            {"    "}Column::new(Modifier::fill().padding(dp(24.0))){"\n"}
            {"        "}.children(cx, |cx| {"{"}{"\n"}
            {"            "}Text::new(<S>&quot;Tessryn&quot;</S>).size(sp(28.0)).mount(cx);{"\n"}
            {"            "}Text::dynamic(<K>move</K> |read| format!(<S>&quot;Count: {"{}"}&quot;</S>, count.get(read))){"\n"}
            {"                "}.mount(cx);{"\n"}
            {"            "}Button::new(<S>&quot;Increment&quot;</S>){"\n"}
            {"                "}.on_click(<K>move</K> |e| count.update(e, |n| *n += 1)){"\n"}
            {"                "}.mount(cx);{"\n"}
            {"        "}{"}"});{"\n"}
            {"}"}
          </CodeBlock>

          <H id="next">Where to go next</H>
          <div className="grid grid-cols-[repeat(auto-fit,minmax(220px,1fr))] gap-3 [&_a]:block [&_a]:rounded-2xl [&_a]:border [&_a]:border-paper-line [&_a]:bg-paper-2 [&_a]:p-5 [&_a]:text-teal [&_a]:no-underline [&_a:hover]:border-rust-paper [&_a:hover]:text-teal [&_span]:mt-1.5 [&_span]:block [&_span]:text-[15px] [&_span]:text-paper-muted">
            <Link href="/why/"><strong>Architecture</strong><span>Layers, phases and invariants</span></Link>
            <Link href="/agents/"><strong>Agent tools</strong><span>CLI, registry and verifier</span></Link>
            <Link href="/community/"><strong>Contributing</strong><span>Work packages and rules</span></Link>
          </div>
    </DocsShell>
  );
}
