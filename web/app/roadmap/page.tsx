import type { Metadata } from "next";
import FlightPath from "../../components/roadmap/FlightPath";
import { Accent, Display, Eyebrow, Fineprint, H2, Lead, Section, StatusBadge, Wrap, cx } from "../../components/ui";
import { getStatus } from "../../lib/status";

export const metadata: Metadata = { title: "Roadmap" };

const cell = "border-b border-paper-line-2 px-5 py-4 text-left align-top";

export default function Roadmap() {
  const status = getStatus();
  const passed = status.gates.filter((g) => g.status === "pass").length;
  return (
    <>
      <section className="pt-18 pb-10">
        <Wrap>
          <Eyebrow>Roadmap · updated {status.updated}</Eyebrow>
          <Display className="mt-4">Evidence-driven,<br /><Accent>not calendar-driven.</Accent></Display>
          <Lead className="mt-7">Each release has an exit gate. Missing devices, tests or reviewers are blockers, never footnotes. Planning ranges are for one experienced developer with AI help — not dates or promises.</Lead>
        </Wrap>
      </section>

      <section className="pb-24">
        <Wrap>
          <FlightPath releases={status.releases} currentIndex={status.currentIndex} />
        </Wrap>
      </section>

      <Section className="paper bg-paper text-teal">
        <Wrap>
          <Eyebrow>MVP 0.1 · Tessryn Tasks</Eyebrow>
          <H2>Eleven gates. <Accent>All of them, or no MVP.</Accent></H2>
          <Lead className="mt-4 mb-10">
            {passed} of {status.gates.length} passed. Thresholds are fixed before evaluation; lowering one after seeing results starts a new evaluation, with the reason disclosed.
          </Lead>
          <div className="overflow-x-auto">
            <table className="w-full min-w-[720px] border-separate border-spacing-0 overflow-clip rounded-[20px] border border-paper-line bg-paper-2 text-[15px] [&_tbody_tr:last-child>*]:border-b-0">
              <thead className="bg-paper font-mono text-xs uppercase tracking-[0.08em] text-paper-muted [&_th]:font-medium">
                <tr>
                  <th scope="col" className={cx(cell, "w-[10%]")}>Gate</th>
                  <th scope="col" className={cx(cell, "w-[18%]")}>Area</th>
                  <th scope="col" className={cx(cell, "w-[56%]")}>Evidence required</th>
                  <th scope="col" className={cx(cell, "w-[16%]")}>Status</th>
                </tr>
              </thead>
              <tbody>
                {status.gates.map((g) => (
                  <tr key={g.id}>
                    <th scope="row" className={cx(cell, "font-mono font-normal text-rust-paper")}>{g.id}</th>
                    <td className={cx(cell, "font-semibold")}>{g.area}</td>
                    <td className={cell}>
                      {g.evidence_required}
                      {g.evidence.length > 0 && (
                        <ul className="mt-2 list-disc pl-4.5 text-sm">
                          {g.evidence.map((e) => <li key={e}>{/^https?:/.test(e) ? <a href={e}>{e}</a> : e}</li>)}
                        </ul>
                      )}
                    </td>
                    <td className={cell}><StatusBadge status={g.status} /></td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </Wrap>
      </Section>

      <Section>
        <Wrap>
          <Eyebrow>Work packages</Eyebrow>
          <H2>Built in dependency order, <Accent>B00 to B16.</Accent></H2>
          <div className="mt-12 grid grid-cols-[repeat(auto-fit,minmax(220px,1fr))] gap-2.5">
            {status.work_packages.map((p) => (
              <div
                key={p.id}
                data-status={p.status}
                className="pkg flex flex-col gap-1.5 rounded-2xl border border-line bg-panel px-4.5 py-4 data-[status=done]:border-peach data-[status=in-progress]:border-teal-lift data-[status=in-progress]:bg-panel-2"
              >
                <span className="flex justify-between font-mono text-xs font-medium">
                  <span className="text-peach">{p.id}</span>
                  <span className={p.status === "not-started" ? "text-muted-3" : "text-peach"}>{p.status}</span>
                </span>
                <strong className="text-base font-semibold">{p.name}</strong>
                {p.note && <p className="text-[13px] leading-[1.45] text-muted-2">{p.note}</p>}
              </div>
            ))}
          </div>

          <Eyebrow className="mt-24">Changelog</Eyebrow>
          <H2>What changed, <Accent>and when.</Accent></H2>
          <ol className="mt-10 flex flex-col">
            {[...status.changelog].reverse().map((c) => (
              <li key={`${c.date}-${c.summary}`} className="grid gap-1 border-t border-line py-4 text-base text-text-2 nav:grid-cols-[140px_minmax(0,1fr)] nav:gap-4">
                <time dateTime={c.date} className="pt-0.5 font-mono text-[13px] text-peach">{c.date}</time>
                <span>
                  {c.summary}
                  {c.packages.length > 0 && <span className="ml-2 font-mono text-xs text-muted-3">{c.packages.join(" · ")}</span>}
                </span>
              </li>
            ))}
          </ol>
          <Fineprint>Generated from status/roadmap.json in the repository. A pull request that changes the framework updates it too.</Fineprint>
        </Wrap>
      </Section>
    </>
  );
}
