@AGENTS.md

Before you finish any task that touched `crates/`, `Cargo.toml`, `Cargo.lock` or another framework path listed in AGENTS.md, update `status/roadmap.json` and run `node tools/check-roadmap.mjs --diff origin/main`. Say in your final message which work packages, gates and changelog entry you changed.
