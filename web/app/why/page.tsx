import type { Metadata } from "next";
import LayerStack from "../../components/why/LayerStack";
import { Accent, Chip, Display, Eyebrow, Fineprint, H2, Lead, Section, Wrap } from "../../components/ui";

export const metadata: Metadata = { title: "Why Tessryn" };

const COMPARE = [
  ["App language", "Rust, for UI and logic", "Dart", "JavaScript / TypeScript"],
  ["Your Rust code", "Called directly: UI and core are one program", "Through FFI bindings, such as flutter_rust_bridge", "Through native modules or JSI bindings"],
  ["UI tests without a device", "The real runtime on a virtual clock, semantic selectors, exact replay", "Widget tests with a fake clock (mature)", "Jest with mocked native views; device tools such as Detox or Maestro"],
  ["Drawing the UI", "Own scene, GPU via wgpu; renderer chosen by device spikes", "Own engine (Impeller)", "Platform native views (Fabric)"],
  ["Release runtime", "Compiled native code, no VM", "AOT-compiled Dart", "JS engine, typically Hermes"],
  ["Updates", "Signals tracked per phase: paint, layout and composition", "Widget rebuilds, element diffing", "React reconciliation"],
  ["Ecosystem", "Almost none yet", "Large: packages, plugins, hiring", "Large, plus Expo services such as over-the-air updates"],
  ["Maturity", "Pre-release — not usable yet", "Stable", "Stable"],
] as const;

const INVALIDATION = [
  ["Paint colour", "Paint and scene update; no recomposition or layout"],
  ["Layer translation", "Composite, plus hit-test and semantics if interactive"],
  ["Font size or text", "Shape and measure; layout only if size changes; paint"],
  ["Parent constraints", "Re-measure affected descendants, place and paint"],
  ["Keyed structural update", "Reconcile the affected scope, layout, paint, semantics"],
  ["Accessibility label", "Semantic update; no GPU frame if pixels are unchanged"],
] as const;

const CHOOSE_TESSRYN = [
  "Your core is already Rust and the bridge to it is the pain",
  "You want UI tests that run in CI without a device and replay exactly",
  "A coding agent writes much of the code and you want its work checked independently",
  "You target modest phones and want predictable memory with no garbage collector",
] as const;

const CHOOSE_OTHER = [
  "You need to ship a production app this year",
  "Your team writes Dart or TypeScript, not Rust",
  "You rely on plugins: maps, payments, ads, analytics",
  "You want platform-native widgets or over-the-air updates",
] as const;

const NON_GOALS = [
  "A general-purpose AI app generator",
  "A new UI language, GPU API or font shaper",
  "Windows, Linux and web before 1.x",
  "Identical pixels across every OS",
  "Any blanket “faster than Flutter” claim",
] as const;

const cell = "border-b border-line px-5 py-4.5 text-left align-top leading-normal";

export default function Why() {
  return (
    <>
      <Section>
        <Wrap>
          <Eyebrow>Why Tessryn</Eyebrow>
          <Display className="mt-4 max-w-[1000px]">Not a faster Flutter.<br /><Accent>A framework you can check.</Accent></Display>
          <Lead className="mt-7">Flutter and Expo are mature, fast enough for most apps, and have ecosystems Tessryn won&apos;t match for years. Tessryn exists for what they can&apos;t offer by design: one Rust program with no bridge to your core, UI tests that use the app the way a person does, and agent work checked by tests the agent can&apos;t edit.</Lead>
          <div className="mt-14 grid gap-4 nav:grid-cols-2">
            {[
              ["North star", "Verified features delivered per developer or agent hour — never by weakening the acceptance tests."],
              ["Runtime scorecard", "Startup, memory, frame pacing and energy on modest phones, published with the method — including where Tessryn loses."],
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
          <Lead className="mt-4 mb-10">Flutter and React Native, with Expo, are mature, proven ecosystems. The Tessryn column is a design, not a result.</Lead>
          <div className="overflow-x-auto">
            <table className="w-full min-w-[720px] border-separate border-spacing-0 overflow-clip rounded-[20px] border border-line text-[15px] [&_tbody_tr:last-child>*]:border-b-0">
              <thead className="bg-panel font-mono text-xs uppercase tracking-[0.08em] text-muted-2 [&_th]:font-medium">
                <tr>
                  <th scope="col" className={`${cell} w-[19%]`}><span className="sr-only">Aspect</span></th>
                  <th scope="col" className={`${cell} w-[31%] text-peach`}>Tessryn (planned)</th>
                  <th scope="col" className={`${cell} w-1/4`}>Flutter</th>
                  <th scope="col" className={`${cell} w-1/4`}>React Native / Expo</th>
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

      <Section id="choose">
        <Wrap>
          <Eyebrow>When to choose what</Eyebrow>
          <H2>Pick the tool that fits.<br /><Accent>Often that isn&apos;t Tessryn.</Accent></H2>
          <div className="mt-12 grid items-stretch gap-4 nav:grid-cols-2">
            <div className="rounded-[20px] border border-peach/50 bg-panel p-7">
              <Eyebrow>Choose Tessryn when</Eyebrow>
              <ul className="mt-6 flex flex-col gap-3.5 text-[17px] leading-normal text-text-2">
                {CHOOSE_TESSRYN.map((t) => <li key={t} className="flex gap-3"><span aria-hidden="true" className="text-peach">✓</span>{t}</li>)}
              </ul>
            </div>
            <div className="rounded-[20px] border border-line p-7">
              <Eyebrow className="text-muted-2">Choose Flutter or Expo when</Eyebrow>
              <ul className="mt-6 flex flex-col gap-3.5 text-[17px] leading-normal text-muted">
                {CHOOSE_OTHER.map((t) => <li key={t} className="flex gap-3"><span aria-hidden="true" className="text-muted-3">→</span>{t}</li>)}
              </ul>
            </div>
          </div>
          <Eyebrow className="mt-14 text-muted-2">Not the goal — yet</Eyebrow>
          <div className="mt-4 flex flex-wrap gap-2">
            {NON_GOALS.map((t) => <Chip key={t}>{t}</Chip>)}
          </div>
        </Wrap>
      </Section>
    </>
  );
}
