# Agent and contributor rules

These rules apply to every change, whether a person or a coding agent (Claude, Codex, Cursor or any other) writes it.

## Roadmap status — required for every framework change

`status/roadmap.json` is the single source of truth for where Tessryn is. The website (`web/`) reads it at build time to show the current release, the MVP gates, the work packages and the changelog. If it goes stale, the public site lies.

**A pull request that changes the framework must update `status/roadmap.json` in the same pull request.** Framework paths are `crates/`, `Cargo.toml`, `Cargo.lock`, `platform/`, `schemas/`, `tools/`, `examples/`, `benches/`, `tests/` and `acceptance/`.

When you change one of those paths:

1. **Work packages.** Find the B00–B16 package your change belongs to. Set its `status` (`not-started` → `in-progress` → `done`) and rewrite its `note` to say, in one sentence, what now exists and what is still missing. `done` means the package's acceptance criteria are met, not just that code was added.
2. **Gates.** Only change an M1–M11 gate's `status` when a real check produced evidence. Add the evidence (a CI run URL, a results file path, a device report) to its `evidence` array. Use `blocked` when a check could not run, `fail` when it ran and failed. Never mark a gate `pass` without evidence, and never mark a blocked or not-run check as passed.
3. **Changelog.** Append one entry at the end of `changelog`: `{"date": "YYYY-MM-DD", "summary": "<what changed, plain words>", "packages": ["B03"]}`. Keep entries oldest first.
4. **Date.** Set `updated` to today's date.
5. **Release.** Only move `current_release` when the current release's exit gate is met. Set that release to `done` and the next one to `in-progress`.
6. **Summary.** If the one-line `summary` no longer describes what exists, rewrite it. Say what is real; don't describe designs as working code.

Then run:

```sh
node tools/check-roadmap.mjs --diff origin/main
```

CI runs the same check on every pull request. If a framework change truly does not affect status (a typo fix in a comment, a lint-only change), a maintainer can add the `no-roadmap-change` label to the pull request instead.

## Claims and evidence

- Performance, accessibility and agent-success figures are targets until a reproducible measurement exists. Don't write them as results, in code comments, docs or on the website.
- Don't edit, skip or weaken tests or acceptance criteria to make a change pass. `acceptance/manifest.json` and the tests it names are the evaluator: never remove, rename or loosen a check there to make a requirement pass, and report the verdict `tessryn verify` gives, including `blocked` and `not-run`.
- Report the commands you actually ran and their results in the pull request.

## Code

- Rust 1.100.1, edition 2024. `unsafe` is forbidden in the workspace unless an accepted decision record allows it for a named module.
- Run the local checks in `CONTRIBUTING.md` before opening a pull request.
- Keep OS SDKs, GPU handles and developer tools out of `tessryn-core`.

## Website

- The site lives in `web/` (Next.js, TypeScript, Tailwind CSS v4, static export, GSAP for animation). Style with Tailwind classes and the colour tokens in `app/globals.css`; reuse the pieces in `components/ui.tsx` instead of adding CSS. GSAP targets plain marker classes (such as `hero__tag`), so keep those when restyling. It uses Bun: run `bun install`, then `bun run typecheck` and `bun run build` in `web/` (`bun run dev` for a local server). Don't add npm, Yarn or pnpm lockfiles.
- Project status on the site comes only from `status/roadmap.json`. Don't hard-code release, gate or package status in page code.
- Every animation must have a `prefers-reduced-motion` path that shows the final state without motion.
