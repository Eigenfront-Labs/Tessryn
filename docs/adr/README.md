# Architecture decision records

An ADR records one architectural decision: the context, the options considered, what was chosen and what follows from it. The PRD lists proposed decisions ADR-001 to ADR-016; each becomes a file here when it's worked on.

- Copy `0000-template.md` to `NNNN-short-title.md`, using the PRD's number where there is one.
- A new ADR starts as **Proposed**. Only the project owner moves it to **Accepted** (PRD §23). An ADR that needs evidence, such as a device spike, stays Proposed until that evidence is linked.
- Don't rewrite an accepted ADR. Supersede it with a new one and link both ways.

| ADR | Title | Status |
|---|---|---|
| [0001](0001-toolchain-and-edition.md) | Rust toolchain and edition | Proposed |
| [0005](0005-renderer-spike.md) | Renderer selection by device spike | Proposed |
| [0009](0009-android-entry-point.md) | One unsafe item for Android's entry point | Accepted |
