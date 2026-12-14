## What changed

<!-- The behaviour change, in plain words. Link the issue or RFC if there is one. -->

## Work package

<!-- Which of B00–B16 this belongs to, and what its status is now. -->

## Checklist

- [ ] Tests that would fail if this change broke (see "Writing tests" in CONTRIBUTING.md)
- [ ] No test, fixture or acceptance check was weakened, skipped or removed to make this pass
- [ ] `status/roadmap.json` updated for framework changes: package status and note, changelog entry, `updated` date. Gates changed only with evidence.
- [ ] `node tools/check-roadmap.mjs --diff origin/main` passes
- [ ] Claims about performance, accessibility or agent success are labelled as targets unless measured
- [ ] Public API or dependency changes were discussed in an issue first

## Commands run

<!-- Paste the commands you ran and their results. At least: -->

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo run -p tessryn-cli -- verify      # report the verdict, including blocked and not-run
```

## Devices

<!-- For platform changes: the device or simulator, OS version and what you checked. Otherwise "none". -->
