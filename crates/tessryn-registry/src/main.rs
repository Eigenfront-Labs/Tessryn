//! `tessryn-registry`: prints the component registry or the diagnostic catalogue.
//!
//! ```text
//! tessryn-registry components  [--revision REV] [--target TRIPLE]
//! tessryn-registry diagnostics [--revision REV] [--target TRIPLE] [--markdown]
//! ```
//!
//! Output is a versioned JSON envelope on standard output. The exit status is 0 for an
//! `ok` reply, 1 for an `error` reply and 2 for bad arguments.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let revision = flag("--revision").unwrap_or_else(|| "unknown".into());
    let target = flag("--target")
        .unwrap_or_else(|| format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS));
    let reply = match args.first().map(String::as_str) {
        Some("components") => tessryn_registry::registry_reply("registry", &revision, &target),
        Some("diagnostics") if args.iter().any(|a| a == "--markdown") => {
            print!(
                "{}",
                tessryn_registry::diagnostics_markdown(&tessryn_registry::diagnostic_catalog())
            );
            return ExitCode::SUCCESS;
        }
        Some("diagnostics") => {
            tessryn_registry::diagnostics_reply("diagnostics", &revision, &target)
        }
        _ => {
            eprintln!(
                "usage: tessryn-registry <components|diagnostics> [--revision REV] [--target TRIPLE] [--markdown]"
            );
            return ExitCode::from(2);
        }
    };
    match reply.to_json() {
        Ok(json) => {
            println!("{json}");
            if reply.status == tessryn_contracts::Status::Ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}
