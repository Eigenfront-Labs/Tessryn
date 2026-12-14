# Contract schemas

Versioned JSON formats used by Tessryn's development tools: the planned CLI, inspector and verifier. The Rust types live in `crates/tessryn-contracts`; this folder holds the fixtures that pin their behaviour. These formats are **proposed** (PRD §19) and their names can change until an RFC freezes them.

## Versions

Every document carries `schema_version` as `"MAJOR.MINOR"`. The schema version is separate from the SDK version and the wire protocol.

- **Before 1.0**, any minor change may break readers, so a reader accepts only its exact version. Version 0.1 readers reject 0.2.
- **From 1.0**, a reader accepts its own major version at its own minor version or older.
- Unknown fields are ignored, so new optional fields don't break old readers. A missing required field, an unknown enum value or an unsupported version fails closed.

## Error codes

Rejections use stable, namespaced codes. A released code keeps its meaning and is never reused.

| Code | Meaning |
|---|---|
| `contract.malformed-json` | The input isn't JSON. |
| `contract.missing-field` | `schema_version` is missing, so the document can't be read at all. |
| `contract.invalid-field` | A field's value is unusable, such as a version written `"v1"`. |
| `contract.unsupported-version` | The schema version isn't one this reader supports. |
| `contract.invalid-document` | A required field is missing or has the wrong type, or an enum value is unknown. |
| `contract.pass-without-evidence` | A requirement reports `pass` with no evidence. |
| `contract.status-without-diagnostic` | A reply reports `error` or `blocked` without a diagnostic saying why. |

The full list of codes, including the `registry.*` codes below, is generated into [`docs/diagnostics.md`](../docs/diagnostics.md).

## Component registry

`tessryn components` prints the registry: an envelope whose `data` lists every public component with its props, defaults, events, accessibility role, stability and supported platforms. It is generated from the compiled `component!` declarations, never by parsing source. `parse_registry` checks the envelope, then the registry rules: valid and unique IDs, a summary for every component, prop and event, defaults that match their kind, and events named `on_…`. A broken rule fails with a `registry.*` code.

## Inspector snapshots

An inspector reply's `data` is one page of a snapshot of the UI's last frame: its session, frame `epoch` and `revision`, the session's capabilities, and nodes in depth-first order. `parse_inspector_page` checks the envelope, then that the page leaks nothing: a field value or key needs the `values` capability, a node marked sensitive shows `[redacted]` for its label and value, no node appears twice, and `partial` is true exactly when `next_cursor` is set. There is no capability for writing state or running code, so a document claiming one is rejected. A broken rule fails with a `snapshot.*` code; refused requests use `inspect.*` codes.

## Verification reports

`tessryn verify --json` replies with a report: the manifest path and SHA-256, whether the manifest matches the committed version, the source revision, whether the tree had uncommitted changes, the compiler version, one result per requirement and a summary. `parse_verification_report` checks that each result is valid (a `pass` needs evidence), that requirement IDs are unique, that the summary counts the results, and that the envelope's status is the one the verdicts call for: `ok` only when every requirement passed, `error` when any failed, `blocked` otherwise. A broken rule fails with a `report.*` code.

## Cargo adapter

`diagnostics_from_cargo` turns `cargo build --message-format=json` output into diagnostics with source locations: `rustc.<code>` for coded compiler errors, `rustc.<lint>` and `clippy.<lint>` for lints. `v0.1/cargo/broken-crate.jsonl` is real Cargo output from a small crate, with its path replaced by `/workspace/broken`.

## Fixtures

`v0.1/fixtures/` holds one file per case. `crates/tessryn-contracts/tests/fixtures.rs` lists the expected outcome for each file and fails if a file has no expectation. To add a case, add the file and its line in that test.
