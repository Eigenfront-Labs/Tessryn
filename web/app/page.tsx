import Link from "next/link";
import Hero from "../components/home/Hero";
import DevFlow from "../components/home/DevFlow";
import RuntimePhases from "../components/home/RuntimePhases";
import TasksPhone from "../components/home/TasksPhone";
import { Accent, Body, Button, Card, CardTitle, Chip, Eyebrow, Fineprint, Grid, H2, Lead, Section, Wrap } from "../components/ui";
import { getStatus } from "../lib/status";

const PILLARS = [
  ["01", "One language, top to bottom", "Screens, state and business logic share one Rust codebase. No JavaScript bridge or VM in the core UI path.", "Shared Rust core"],
  ["02", "Work only when needed", "Phase-aware invalidation: a colour change repaints without re-running layout. Idle screens request no frames.", "Gates M2 · M9"],
  ["03", "Facts for agents", "A registry generated from compiled types, stable diagnostic codes and a semantic inspector, all behind a JSON CLI.", "Gates M6 · M7"],
  ["04", "No AI in your release", "Agent tooling is a development plane. Release apps run offline with no inspector, MCP or LLM dependency.", "Gate M10"],
] as const;

export default function Home() {
  const status = getStatus();
  return (
    <>
      <Hero phase={status.current.version} />

      <section className="border-y border-line bg-ink-2">
        <Wrap className="flex flex-wrap items-center justify-between gap-x-10 gap-y-4 py-6">
          <Eyebrow className="text-muted-2">Status — updated {status.updated}</Eyebrow>
          <p className="flex-[1_1_520px] text-[15px] text-text-2">
            {status.summary} Every gate starts at <span className="font-mono text-sm text-peach">not-run</span> until evidence exists.{" "}
            <Link href="/roadmap/">See the roadmap</Link>
          </p>
        </Wrap>
      </section>

      <Section>
        <Wrap>
          <Eyebrow>Different by design</Eyebrow>
          <H2>Rust UI isn&apos;t new.<br /><Accent>The combination is the bet.</Accent></H2>
          <Grid className="mt-12">
            {PILLARS.map(([n, title, body, foot]) => (
              <Card key={n} data-perch className="flex min-h-60 flex-col gap-3.5">
                <span className="font-mono text-[13px] text-peach">{n}</span>
                <CardTitle>{title}</CardTitle>
                <Body>{body}</Body>
                <span className="mt-auto font-mono text-xs text-muted-3">{foot}</span>
              </Card>
            ))}
          </Grid>
          <Body className="mt-7">
            Makepad, Xilem, Repose and others explore similar ideas. Tessryn will publish comparisons — including the ones it loses.{" "}
            <Link href="/why/">How it compares</Link>
          </Body>
        </Wrap>
      </Section>

      <section className="pb-28" id="flow">
        <Wrap>
          <Eyebrow>The development flow</Eyebrow>
          <H2>Your agent works from facts,<br /><Accent>not from guesses.</Accent></H2>
          <Lead className="mt-4">Every step has a command with versioned JSON output. Humans and coding agents use the same tools. Nothing here runs in your release build.</Lead>
          <DevFlow />
        </Wrap>
      </section>

      <Section className="paper bg-paper text-teal">
        <Wrap>
          <Eyebrow>Inside the runtime</Eyebrow>
          <H2>A tap becomes a frame —<br /><Accent>with only the work it needs.</Accent></H2>
          <RuntimePhases />
          <Fineprint>Design targets for gates M2 and M9. Not yet measured.</Fineprint>
        </Wrap>
      </Section>

      <Section>
        <Wrap className="grid items-center gap-16 nav:grid-cols-[minmax(0,0.9fr)_minmax(0,1.1fr)]">
          <TasksPhone />
          <div>
            <Eyebrow>The first milestone</Eyebrow>
            <H2>Tessryn Tasks.<br /><Accent>Small app, hard proof.</Accent></H2>
            <Lead className="mt-7">
              One offline task list in shared Rust, running on a real Android phone, a real iPhone and a macOS dev host. Keyed rows, text input, VoiceOver and
              TalkBack, a 100k-row virtualisation test, and an agent that must pass held-out tasks it can&apos;t edit.
            </Lead>
            <Eyebrow className="mt-12 text-muted-2">MVP gates</Eyebrow>
            <div className="mt-4 flex flex-wrap gap-2">
              {status.gates.map((g) => (
                <Chip key={g.id}><b className="font-medium text-peach">{g.id}</b> {g.area} · {g.status}</Chip>
              ))}
            </div>
            <p className="mt-7"><Link href="/roadmap/" className="font-semibold">See the full roadmap</Link></p>
          </div>
        </Wrap>
      </Section>

      <section className="pb-28">
        <Wrap>
          <div className="flex flex-wrap items-end justify-between gap-8 rounded-[32px] border border-line bg-panel p-[clamp(32px,6vw,72px)]">
            <div className="max-w-[640px]">
              <Eyebrow>Open source, from commit one</Eyebrow>
              <H2>Help build <Accent>the foundation.</Accent></H2>
              <Lead className="mt-4">Renderer spikes on real devices, schema fixtures, the core identity crate. Small PRs, public decisions, evidence before claims.</Lead>
            </div>
            <div className="flex flex-wrap gap-3">
              <Button href="/community/">Start contributing</Button>
              <Button href="https://github.com/Eigenfront-Labs/Tessryn" variant="ghost">View the repo</Button>
            </div>
          </div>
        </Wrap>
      </section>
    </>
  );
}
