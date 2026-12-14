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

## Fixtures

`v0.1/fixtures/` holds one file per case. `crates/tessryn-contracts/tests/fixtures.rs` lists the expected outcome for each file and fails if a file has no expectation. To add a case, add the file and its line in that test.
