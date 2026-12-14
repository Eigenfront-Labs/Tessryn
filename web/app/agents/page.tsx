import type { Metadata } from "next";
import AgentLoop from "../../components/agents/AgentLoop";
import { Accent, Body, Card, Display, Eyebrow, Fineprint, Grid, H2, Lead, Section, StatusBadge, Wrap, cx } from "../../components/ui";

export const metadata: Metadata = { title: "Agent tools" };

const COMMANDS = [
  ["tessryn doctor --json", "Checks SDK, NDK, Xcode and targets without changing your machine."],
  ["tessryn components --json", "The registry: widgets, properties, events, semantics and supported targets."],
  ["tessryn check --json", "Cargo diagnostics wrapped in stable, namespaced codes with source spans."],
  ["tessryn test --json", "Deterministic headless tests: virtual time, semantic selectors, controlled I/O."],
  ["tessryn inspect --json", "A debug session snapshot: tree, geometry, semantics, phase counters."],
  ["tessryn verify --json", "Requirements mapped to evidence, each pass, fail, blocked or not-run."],
] as const;

const ENVELOPE = `{
  "schema_version": "0.1",
  "request_id": "r1",
  "status": "ok",
  "sdk_revision": "<git-sha>",
  "target": "aarch64-linux-android",
  "capabilities": ["registry", "headless-test"],
  "data": {},
  "diagnostics": [],
  "next_cursor": null
}`;

const STATUSES = [
  ["pass", "The assertion ran and held, with evidence attached. The only status that counts as success."],
  ["fail", "It ran and didn't hold. Reported with the evidence, never hidden."],
  ["blocked", "Couldn't run — a missing device, reviewer or toolchain. Never relabelled as passed."],
  ["not-run", "The starting state of every gate, until a real check produces evidence."],
] as const;

const STATS = [
  ["12 / 15", "MVP target: 5 held-out tasks, 3 trials each, independently checked. Every failure reported."],
  ["20+ tasks", "At alpha, compared against Flutter and React Native with their own agent tooling."],
  ["50 tasks", "At beta, including cross-platform bugs and regression diagnosis."],
] as const;

export default function Agents() {
  return (
    <>
      <section className="py-18">
        <Wrap className="grid items-center gap-10 nav:grid-cols-[minmax(0,0.9fr)_minmax(0,1.1fr)]">
          <div className="flex flex-col gap-6">
            <Eyebrow>The agent development plane</Eyebrow>
            <Display>Discover. Inspect.<br /><Accent>Verify.</Accent></Display>
            <Lead>Deterministic tools, not an embedded LLM. Any coding agent that can run a CLI can use them — no vendor account, no lock-in. People use exactly the same commands.</Lead>
            <Body className="text-muted-2">Select a step on the loop to see what it hands to the next.</Body>
          </div>
          <AgentLoop />
        </Wrap>
      </section>

      <Section className="border-y border-line bg-ink-2">
        <Wrap>
          <Eyebrow>CLI first</Eyebrow>
          <H2>Six commands. <Accent>One JSON envelope.</Accent></H2>
          <Lead className="mt-4">JSON on stdout, progress on stderr, exit code 0 only on success. Outputs are bounded and paginated. A thin MCP adapter arrives at alpha — over the same commands, with no logic of its own.</Lead>
          <Grid min={280} className="mt-12">
            {COMMANDS.map(([cmd, desc]) => (
              <Card key={cmd} data-perch className="flex flex-col gap-2.5 p-6">
                <code className="font-mono text-[15px] text-peach">{cmd}</code>
                <Body className="text-text-2">{desc}</Body>
              </Card>
            ))}
          </Grid>
          <pre className="mt-8 overflow-x-auto whitespace-pre-wrap rounded-[20px] border border-line bg-code p-6 font-mono text-[13px] leading-[1.7] text-text-2">{ENVELOPE}</pre>
        </Wrap>
      </Section>

      <Section>
        <Wrap>
          <Eyebrow>The verifier</Eyebrow>
          <H2>Four statuses. <Accent>Only one counts.</Accent></H2>
          <Grid min={240} className="mt-12">
            {STATUSES.map(([k, d]) => (
              <div key={k} className={cx("flex min-h-45 flex-col gap-2.5 rounded-[20px] border p-6", k === "pass" ? "border-teal-lift bg-panel-2" : "border-line bg-panel")}>
                <StatusBadge status={k} className="self-start px-3 py-1 text-[13px]" />
                <Body className={k === "pass" ? "text-paper" : "text-text-2"}>{d}</Body>
              </div>
            ))}
          </Grid>
          <Lead className="mt-7 max-w-[760px]">
            Held-out acceptance tests and benchmark harnesses are protected from the agent. Results are tied to the source revision and configuration. Headless tests
            never stand in for required device checks — IME, VoiceOver and TalkBack are tested on real phones.
          </Lead>
        </Wrap>
      </Section>

      <Section className="paper bg-paper text-teal">
        <Wrap>
          <Eyebrow>Production separation</Eyebrow>
          <H2>Agents help you build. <Accent>They don&apos;t ship with it.</Accent></H2>
          <div className="mt-12 grid gap-4 nav:grid-cols-2 [&_ul]:mt-4.5 [&_ul]:flex [&_ul]:list-disc [&_ul]:flex-col [&_ul]:gap-2.5 [&_ul]:pl-5 [&_ul]:text-[17px] [&_ul]:leading-[1.45]">
            <div className="rounded-3xl border-[1.5px] border-dashed border-teal p-8">
              <Eyebrow className="text-paper-muted">Development plane</Eyebrow>
              <ul>
                <li>CLI, registry, verifier, optional MCP</li>
                <li>Inspector: debug-only, opt-in, local and authenticated</li>
                <li>Read-only by default, values redacted</li>
                <li>No eval, raw memory, shell or remote clients</li>
              </ul>
            </div>
            <div className="rounded-3xl bg-teal p-8 text-paper">
              <Eyebrow className="text-peach paper:text-peach">Your release app</Eyebrow>
              <ul>
                <li>No inspector listener or agent tooling</li>
                <li>No LLM or MCP dependency</li>
                <li>Runs offline</li>
                <li>Checked by a dependency audit and negative endpoint tests</li>
              </ul>
            </div>
          </div>
        </Wrap>
      </Section>

      <Section>
        <Wrap>
          <Eyebrow>Proving it</Eyebrow>
          <H2>Agent claims get <Accent>benchmarks too.</Accent></H2>
          <Grid min={240} className="mt-12">
            {STATS.map(([n, d]) => (
              <div key={n} className="border-t-2 border-rust pt-5">
                <strong className="text-[44px] tracking-[-0.04em]">{n}</strong>
                <Body className="mt-4">{d}</Body>
              </div>
            ))}
          </Grid>
          <Fineprint>Research targets — not measured results.</Fineprint>
        </Wrap>
      </Section>
    </>
  );
}
