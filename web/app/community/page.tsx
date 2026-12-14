import type { Metadata } from "next";
import PrChecklist from "../../components/community/PrChecklist";
import { Accent, Body, Button, Card, CardTitle, Display, Eyebrow, Grid, H2, Lead, Section, Wrap } from "../../components/ui";

export const metadata: Metadata = { title: "Community" };

const GITHUB = "https://github.com/Eigenfront-Labs/Tessryn";

const ASKS = [
  ["B02 · needs hardware", "Run a device spike", "Bring up a wgpu surface on a real Android or iOS phone and record suspend, resume and resize behaviour."],
  ["B01", "Write schema fixtures", "Typed serde records and JSON fixtures for the versioned envelope, including unknown-version and error cases."],
  ["B03", "Identity and signals", "Generational arena, scoped signals and randomized incremental-vs-full equivalence tests."],
  ["Review", "Review unsafe and FFI", "Independent review of unsafe and security boundaries is a hard blocker for stable releases."],
  ["Devices", "Test accessibility", "VoiceOver, TalkBack, IME and Hindi, Arabic or CJK input — checked on real phones, not simulated."],
  ["RFCs", "Shape the design", "Discuss MSRV, minimum OS versions, renderer fallback and API ergonomics in public RFCs."],
] as const;

const PRINCIPLES = [
  ["Correctness, then speed, then convenience", "Never trade safety, accessibility or rendering correctness for benchmark numbers."],
  ["One shared Rust application model", "Platform behaviour lives behind documented contracts. No mandatory WebView or JS runtime."],
  ["Own the architecture, reuse primitives", "Don't reinvent font shaping, GPU APIs or cryptography for branding."],
  ["Work only when needed", "Track invalidation by phase. Idle screens request no frames."],
  ["Bound memory and work", "Queues, caches, atlases and workers all have explicit limits."],
  ["Safety and portability by design", "Safe Rust in the core; audited unsafe only where required; proven on real devices."],
  ["Accessibility is functional", "Semantics, dynamic text, bidi and IME can't be postponed past advertised readiness."],
  ["Accountable open source", "Public decisions, reviewable code, reproducible tests and no hidden telemetry."],
] as const;

const PROCESS = [
  ["01", "Proposal", "Context, motivation and the contract you want to change."],
  ["02", "Public RFC", "Required for public API, runtime, scene, renderer, plugin ABI, dependencies or licensing."],
  ["03", "Review", "Alternatives, performance and safety, platform impact, test plan, migration."],
  ["04", "Accepted ADR", "Decision, date, owner, evidence and supersession links — kept forever."],
] as const;

export default function Community() {
  return (
    <>
      <section className="pt-18 pb-24">
        <Wrap>
          <Eyebrow>Community</Eyebrow>
          <Display className="mt-4">Small PRs. Public decisions.<br /><Accent>Evidence first.</Accent></Display>
          <Lead className="mt-7">Tessryn is built in the open from the first commit. The engineering rules apply to everyone equally — maintainers, contributors and AI-assisted changes alike.</Lead>
          <div className="mt-7 flex flex-wrap gap-3">
            <Button href={GITHUB}>Open the repository</Button>
            <Button href={`${GITHUB}/blob/main/CONTRIBUTING.md`} variant="ghost">Contribution guide</Button>
          </div>
        </Wrap>
      </section>

      <Section className="border-y border-line bg-ink-2">
        <Wrap>
          <Eyebrow>Where help matters now</Eyebrow>
          <H2>Pick up <Accent>a real piece of the foundation.</Accent></H2>
          <Grid min={270} className="mt-12">
            {ASKS.map(([tag, title, body]) => (
              <Card key={title} data-perch className="flex min-h-52 flex-col gap-3">
                <span className="font-mono text-xs text-peach">{tag}</span>
                <CardTitle className="text-[22px]">{title}</CardTitle>
                <Body>{body}</Body>
              </Card>
            ))}
          </Grid>
        </Wrap>
      </Section>

      <Section id="constitution">
        <Wrap>
          <Eyebrow>Engineering constitution</Eyebrow>
          <H2>Eight principles <Accent>that bind every change.</Accent></H2>
          <ol className="mt-12 grid grid-cols-[repeat(auto-fit,minmax(280px,1fr))] gap-x-10">
            {PRINCIPLES.map(([t, b], i) => (
              <li key={t} className="flex gap-4.5 border-t border-line py-5.5">
                <span className="pt-1 font-mono text-[13px] font-medium text-peach">0{i + 1}</span>
                <span>
                  <strong className="block text-[19px] font-semibold tracking-[-0.02em]">{t}</strong>
                  <small className="mt-1.5 block text-[15px] leading-[1.55] text-muted-2">{b}</small>
                </span>
              </li>
            ))}
          </ol>
        </Wrap>
      </Section>

      <Section className="paper bg-paper text-teal">
        <Wrap><PrChecklist /></Wrap>
      </Section>

      <Section>
        <Wrap>
          <Eyebrow>How decisions are made</Eyebrow>
          <H2>From proposal <Accent>to accepted decision.</Accent></H2>
          <Grid min={220} className="mt-12">
            {PROCESS.map(([n, t, b]) => (
              <div key={n} className="border-t-2 border-rust pt-5">
                <span className="font-mono text-xs text-peach">{n}</span>
                <strong className="mt-2 block text-[22px] tracking-[-0.025em]">{t}</strong>
                <Body className="mt-4">{b}</Body>
              </div>
            ))}
          </Grid>
          <Body className="mt-10">Founder-led governance to start, with subsystem maintainers added through a documented process. DCO sign-off and a private security contact will be published before public contributions open.</Body>
        </Wrap>
      </Section>
    </>
  );
}
