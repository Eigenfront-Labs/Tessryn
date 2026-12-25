import Link from "next/link";
import { CodeBlock } from "../docs/DocsBits";
import { Accent, Body, Card, CardTitle, Eyebrow, Fineprint, H2, Lead, StatusBadge, Wrap } from "../ui";

// Adapted from crates/tessryn-test/tests/tasks.rs: same harness calls, shortened script.
const TEST = `#[test]
fn tasks_survive_a_restart() -> Result<(), TestError> {
    let store = Rc::new(MemoryStorage::new());
    let phone = Size::new(360.0, 640.0);
    let mut h = Harness::new(phone, app(store.clone()))?;

    h.set_text(&id("draft"), "Buy milk")?;
    h.tap(&id("add"))?;   // hit-tested like a finger
    h.tap(&id("task-1"))?;
    expect_eq("done", h.checked("checkbox"), vec![Some(true)])?;

    // Reopen the app: the list comes back from storage.
    let h2 = Harness::new(phone, app(store))?;
    expect_eq("kept", h2.labels("checkbox"), vec!["Buy milk".into()])
}`;

function Highlighted({ code }: { code: string }) {
  return code.split("\n").map((line, i) => {
    const at = line.indexOf("//");
    return (
      <span key={i} className="block">
        {at < 0 ? line : <>{line.slice(0, at)}<span className="text-muted-3">{line.slice(at)}</span></>}
        {"\n"}
      </span>
    );
  });
}

const PROOFS = [
  ["Same inputs, same frames", "Twenty seeded random sessions each run twice and must match exactly: frames, scene, semantic tree and storage.", "the_same_inputs_give_the_same_frames_scene_and_semantics"],
  ["Taps go through the real hit test", "A tap lands at the centre of the node, through the same input path a phone uses. A covered button fails with test.tap-intercepted.", "Composer::dispatch"],
  ["Tests that catch bugs", "The task-list acceptance script runs against deliberately broken versions of the app. Every broken version must fail it.", "every_injected_bug_is_caught"],
  ["A verifier the agent can't edit", "tessryn verify runs each check in the acceptance manifest itself and records pass, fail, blocked or not-run. It takes no results as input.", "tessryn verify"],
] as const;

export default function ProvenByTests({ gate }: { gate?: { id: string; status: string } }) {
  return (
    <section className="pb-28" id="tests">
      <Wrap>
        <Eyebrow>Testable by design</Eyebrow>
        <H2>Tests that use your app<br /><Accent>the way a person does.</Accent></H2>
        <Lead className="mt-4">
          The test harness drives the real runtime on a virtual clock. It finds controls by role, label or test ID, never by pixel coordinates, and it needs no
          phone, simulator or OS. A full UI test runs inside <span className="font-mono text-[0.9em] text-text-2">cargo test</span>.
        </Lead>

        <div className="mt-12 grid items-start gap-6 nav:grid-cols-[minmax(0,1.1fr)_minmax(0,0.9fr)]">
          <div className="[&>div]:mt-0">
            <CodeBlock><Highlighted code={TEST} /></CodeBlock>
            <Fineprint>
              Shortened from crates/tessryn-test/tests/tasks.rs.
            </Fineprint>
          </div>
          <div className="grid gap-4 sm:grid-cols-2 nav:grid-cols-1 xl:grid-cols-2">
            {PROOFS.map(([title, body, foot]) => (
              <Card key={title} data-perch className="flex flex-col gap-3 p-6">
                <CardTitle className="text-[19px]">{title}</CardTitle>
                <Body className="text-[15px]">{body}</Body>
                <span className="mt-auto break-all font-mono text-[11px] text-muted-3">{foot}</span>
              </Card>
            ))}
          </div>
        </div>

        <div className="mt-8 flex flex-wrap items-center gap-x-4 gap-y-3 rounded-[20px] border border-line bg-ink-2 px-6 py-5">
          <Body className="flex-[1_1_480px] text-[15px]">
            <b className="font-semibold text-text-2">What headless tests can&apos;t show:</b> native text input, screen readers, real fonts, GPU output and speed. Those need
            device runs, and Tessryn says so instead of reporting a pass.
          </Body>
          {gate && (
            <span className="flex items-center gap-2 font-mono text-xs text-muted-2">
              Gate {gate.id} <StatusBadge status={gate.status} />
            </span>
          )}
          <Link href="/agents/" className="text-[15px] font-semibold">How agents use it</Link>
        </div>
      </Wrap>
    </section>
  );
}
