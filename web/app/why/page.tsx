import type { Metadata } from "next";
import LayerStack from "../../components/why/LayerStack";
import { Accent, Display, Eyebrow, Fineprint, H2, Lead, Section, Wrap } from "../../components/ui";

export const metadata: Metadata = { title: "Why Tessryn" };

const COMPARE = [
  ["App language", "Rust, for UI and logic", "Dart", "JavaScript / TypeScript"],
  ["Drawing the UI", "Own scene, GPU via wgpu; renderer chosen by device spikes", "Own engine (Impeller)", "Platform native views (Fabric)"],
  ["Release runtime", "Compiled native code, no VM", "AOT-compiled Dart", "JS engine, typically Hermes"],
  ["Updates", "Signals tracked per phase: paint, layout and composition", "Widget rebuilds, element diffing", "React reconciliation"],
  ["Maturity", "Pre-release — not usable yet", "Stable, large ecosystem", "Stable, large ecosystem"],
] as const;

const INVALIDATION = [
  ["Paint colour", "Paint and scene update; no recomposition or layout"],
  ["Layer translation", "Composite, plus hit-test and semantics if interactive"],
  ["Font size or text", "Shape and measure; layout only if size changes; paint"],
  ["Parent constraints", "Re-measure affected descendants, place and paint"],
  ["Keyed structural update", "Reconcile the affected scope, layout, paint, semantics"],
  ["Accessibility label", "Semantic update; no GPU frame if pixels are unchanged"],
] as const;

const cell = "border-b border-line px-5 py-4.5 text-left align-top leading-normal";

export default function Why() {
  return (
    <>
      <Section>
        <Wrap>
          <Eyebrow>Why Tessryn</Eyebrow>
          <Display className="mt-4 max-w-[1000px]">Fast because it does less.<br /><Accent>Trusted because it proves it.</Accent></Display>
          <Lead className="mt-7">Choosing Rust doesn&apos;t make an app fast. Doing less work, bounding memory and delivering frames on time does. Tessryn is built around that — and around giving every claim a reproducible measurement.</Lead>
          <div className="mt-14 grid gap-4 nav:grid-cols-2">
            {[
              ["Runtime scorecard", "Startup, memory, frame pacing, energy and correctness — against equivalent Flutter and React Native apps."],
              ["North star", "Verified features delivered per developer or agent hour — never by weakening the acceptance tests."],
            ].map(([k, v]) => (
              <div key={k} className="rounded-[20px] border border-line bg-panel p-7">
                <Eyebrow className="text-muted-2">{k}</Eyebrow>
                <p className="mt-4 text-[26px] font-semibold leading-[1.2] tracking-[-0.03em]">{v}</p>
              </div>
            ))}
          </div>
        </Wrap>
      </Section>

      <Section className="border-y border-line bg-ink-2">
        <LayerStack />
      </Section>

      <Section>
        <Wrap>
          <Eyebrow>How it compares</Eyebrow>
          <H2>Honest about where it stands.</H2>
          <Lead className="mt-4 mb-10">Flutter and React Native are mature, proven ecosystems. The Tessryn column is a design, not a result.</Lead>
          <div className="overflow-x-auto">
            <table className="w-full min-w-[720px] border-separate border-spacing-0 overflow-clip rounded-[20px] border border-line text-[15px] [&_tbody_tr:last-child>*]:border-b-0">
              <thead className="bg-panel font-mono text-xs uppercase tracking-[0.08em] text-muted-2 [&_th]:font-medium">
                <tr>
                  <th scope="col" className={`${cell} w-[19%]`}><span className="sr-only">Aspect</span></th>
                  <th scope="col" className={`${cell} w-[31%] text-peach`}>Tessryn (planned)</th>
                  <th scope="col" className={`${cell} w-1/4`}>Flutter</th>
                  <th scope="col" className={`${cell} w-1/4`}>React Native</th>
                </tr>
              </thead>
              <tbody>
                {COMPARE.map(([row, t, f, rn]) => (
                  <tr key={row}>
                    <th scope="row" className={`${cell} font-semibold`}>{row}</th>
                    <td className={`${cell} bg-panel`}>{t}</td>
                    <td className={cell}>{f}</td>
                    <td className={cell}>{rn}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <Fineprint>Comparative performance claims wait until they&apos;re replicated on real workloads.</Fineprint>
        </Wrap>
      </Section>

      <Section className="paper bg-paper text-teal">
        <Wrap className="grid items-start gap-12 nav:grid-cols-[minmax(0,0.8fr)_minmax(0,1.2fr)]">
          <div>
            <Eyebrow>Phase-aware invalidation</Eyebrow>
            <H2>Every change pays <Accent>only its own cost.</Accent></H2>
            <Lead className="mt-7">Each node keeps dirty flags per phase. The scheduler runs phases in order and prunes what didn&apos;t change — and a full rebuild stays in the test suite as the oracle it must match.</Lead>
          </div>
          <table className="w-full border-collapse text-base [&_td]:border-b [&_td]:border-paper-line [&_td]:py-4 [&_td]:pl-4 [&_th]:border-b [&_th]:border-paper-line [&_th]:py-4 [&_th]:text-left [&_th]:align-top">
            <thead className="font-mono text-xs uppercase tracking-[0.08em] text-paper-muted [&_th]:font-medium">
              <tr><th scope="col" className="w-[38%]">Change</th><th scope="col" className="w-[62%] pl-4">Minimum work</th></tr>
            </thead>
            <tbody>
              {INVALIDATION.map(([c, w]) => <tr key={c}><th scope="row" className="font-semibold">{c}</th><td>{w}</td></tr>)}
            </tbody>
          </table>
        </Wrap>
      </Section>

      <Section>
        <Wrap className="grid items-start gap-12 nav:grid-cols-2">
          <div>
            <Eyebrow>Who it&apos;s for</Eyebrow>
            <H2 className="text-[clamp(32px,3.6vw,48px)]">Rust developers shipping mobile apps.</H2>
            <ul className="mt-7 flex flex-col gap-3.5 text-[17px] leading-normal text-text-2">
              <li>Teams with a shared Rust business core</li>
              <li>Offline-first and data-heavy apps on modest devices</li>
              <li>Finance, communication and on-device computation</li>
              <li>A Rust-capable developer supervising a coding agent</li>
            </ul>
          </div>
          <div>
            <Eyebrow>Not the goal — yet</Eyebrow>
            <H2 className="text-[clamp(32px,3.6vw,48px)]">Scope stays narrow on purpose.</H2>
            <ul className="mt-7 flex flex-col gap-3.5 text-[17px] leading-normal text-muted-2">
              <li>A general-purpose AI app generator</li>
              <li>A new UI language, GPU API or font shaper</li>
              <li>Windows, Linux and web before 1.x</li>
              <li>Identical pixels across every OS</li>
              <li>Any blanket &ldquo;faster than Flutter&rdquo; claim</li>
            </ul>
          </div>
        </Wrap>
      </Section>
    </>
  );
}
