# Acceptance manifest

`manifest.json` lists the requirements `tessryn verify` checks. Each requirement has a unique ID, the MVP gate it is evidence for, one or more checks, and the limitations a pass doesn't cover.

The verifier runs every check itself and takes no results as input:

- A `cargo-test` check runs one test by exact name with `cargo test -p <package> --test <target> -- --exact <test>` (`--lib` when the target is `lib`). It passes only if that exact test reports `ok` and the run exits with 0. A missing or ignored test is `not-run`; a failure, a timeout or code that doesn't compile is `fail`.
- A `device` check is `blocked` until there is a device runner. A device result is never inferred from a headless test.

A requirement passes only if every check passes; otherwise it takes its worst check's verdict (fail, then blocked, then not-run). The reply's status is `ok` only when every requirement passed, `error` when any failed and `blocked` otherwise.

The report records the manifest's SHA-256, whether it matches the committed version, the source revision, whether the tree had uncommitted changes, and the compiler version. A report made from an edited manifest carries a `verify.manifest-modified` warning; CI runs `tessryn verify --json --require-committed`, which refuses to run on one.

## Who may change it

This file and the tests it names are the evaluator. Changes need a maintainer's review. Agents and contributors must not weaken, remove or rename a check to make a requirement pass; add a new requirement instead, and report the old one's real verdict.
