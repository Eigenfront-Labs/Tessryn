//! The `tessryn` command (PRD §18.6): `doctor`, `components`, `diagnostics`, `check`,
//! `test`, `inspect` and `verify`.
//!
//! By default a command prints readable, coloured text. With `--json` it prints one
//! versioned JSON envelope on standard output and nothing else, for tools and agents;
//! progress goes to standard error. Both forms come from the same reply. The exit
//! status follows the reply's status: 0 for `ok`, 1 for `error`, 3 for `blocked`, and 2
//! for arguments the command doesn't understand. Commands run Cargo; they never install, update or
//! change anything outside the workspace's `target` folder.
//!
//! This crate belongs to the development plane: release apps never link it.

#![warn(missing_docs)]

pub mod process;
pub mod sha256;
pub mod theme;
pub mod verify;

use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::time::Duration;

use process::Outcome;
use serde_json::{Value, json};
use tessryn_contracts::{
    Diagnostic, DiagnosticCode, Envelope, Provenance, Severity, Status, Verdict,
    diagnostics_from_cargo,
};
use tessryn_types::DiagnosticDoc;
use tessryn_types::DiagnosticLevel::{Error, Warning};
use theme::{ColorMode, Mark, Painter, color_mode, palette};

/// Most diagnostics one reply carries; the rest are counted, not sent.
pub const MAX_DIAGNOSTICS: usize = 500;

/// Every code the command reports.
pub const DIAGNOSTICS: &[DiagnosticDoc] = &[
    DiagnosticDoc {
        code: "cli.bad-arguments",
        level: Error,
        summary: "The command or its options weren't understood.",
        fix: "Run tessryn help for the commands and options.",
    },
    DiagnosticDoc {
        code: "cli.no-workspace",
        level: Error,
        summary: "No Cargo workspace was found in this folder or above it.",
        fix: "Run the command inside a Tessryn workspace.",
    },
    DiagnosticDoc {
        code: "cli.command-failed",
        level: Error,
        summary: "Cargo exited with an error and gave no diagnostics to explain it.",
        fix: "Read the stderr excerpt in the message, or run the Cargo command by hand.",
    },
    DiagnosticDoc {
        code: "cli.timeout",
        level: Error,
        summary: "A Cargo command ran past its time limit and was stopped.",
        fix: "Look for a hanging test, or raise the limit with --timeout-secs.",
    },
    DiagnosticDoc {
        code: "cli.tests-failed",
        level: Error,
        summary: "One or more tests failed.",
        fix: "Run the failing tests named in data.failures one at a time to see their output.",
    },
    DiagnosticDoc {
        code: "cli.output-truncated",
        level: Warning,
        summary: "There were more diagnostics than one reply carries, so only the first 500 were sent.",
        fix: "Fix the first errors and run the command again.",
    },
    DiagnosticDoc {
        code: "cli.no-transport",
        level: Warning,
        summary: "There is no connection to a running app yet, so live inspection can't run.",
        fix: "Use the inspector from a headless test until the debug transport lands.",
    },
    DiagnosticDoc {
        code: "doctor.toolchain-mismatch",
        level: Error,
        summary: "The Rust compiler isn't the version pinned in rust-toolchain.toml.",
        fix: "Install the pinned version with rustup; the command doesn't change toolchains itself.",
    },
    DiagnosticDoc {
        code: "doctor.missing-tool",
        level: Error,
        summary: "A tool the workspace needs, such as cargo, isn't installed or can't run.",
        fix: "Install the tool named in the message.",
    },
    DiagnosticDoc {
        code: "doctor.missing-target",
        level: Warning,
        summary: "A Rust target needed to build for a phone isn't installed.",
        fix: "Run the rustup target add command in the item's fix field.",
    },
    DiagnosticDoc {
        code: "doctor.missing-ndk",
        level: Warning,
        summary: "No Android NDK was found, so Android builds can't run.",
        fix: "Install the NDK and set ANDROID_NDK_HOME to its folder.",
    },
    DiagnosticDoc {
        code: "doctor.missing-xcode",
        level: Warning,
        summary: "Xcode's command-line tools weren't found, so iOS builds can't run.",
        fix: "Install Xcode and run xcode-select --install.",
    },
    DiagnosticDoc {
        code: "doctor.unsupported-host",
        level: Warning,
        summary: "This computer can't build for the platform, such as iOS on Linux.",
        fix: "Build that platform on a supported computer, such as a Mac for iOS.",
    },
    DiagnosticDoc {
        code: "verify.bad-manifest",
        level: Error,
        summary: "The acceptance manifest is missing or invalid.",
        fix: "Check acceptance/manifest.json against the format in acceptance/README.md.",
    },
    DiagnosticDoc {
        code: "verify.manifest-modified",
        level: Warning,
        summary: "The acceptance manifest differs from the committed version, so the report isn't evidence for the committed requirements.",
        fix: "Commit the manifest change through review, or restore it.",
    },
    DiagnosticDoc {
        code: "verify.empty-manifest",
        level: Warning,
        summary: "Nothing passed because the manifest lists no requirements.",
        fix: "Add requirements to the manifest.",
    },
    DiagnosticDoc {
        code: "verify.test-failed",
        level: Error,
        summary: "A required test ran and failed.",
        fix: "Run the test by name to see its output; the log path is in the report.",
    },
    DiagnosticDoc {
        code: "verify.build-failed",
        level: Error,
        summary: "A required test's code doesn't compile.",
        fix: "Run tessryn check to see the compiler errors.",
    },
    DiagnosticDoc {
        code: "verify.timeout",
        level: Error,
        summary: "A required test ran past its time limit and was stopped.",
        fix: "Look for a hang or an unbounded loop in the test.",
    },
    DiagnosticDoc {
        code: "verify.test-missing",
        level: Warning,
        summary: "No test with the required name ran, so the requirement is not-run, never passed.",
        fix: "Check the package, target and exact test name in the manifest.",
    },
    DiagnosticDoc {
        code: "verify.test-ignored",
        level: Warning,
        summary: "A required test is marked #[ignore], so it didn't run.",
        fix: "Remove #[ignore] or replace the check.",
    },
    DiagnosticDoc {
        code: "verify.tool-missing",
        level: Warning,
        summary: "Cargo couldn't be started, so the check is blocked.",
        fix: "Install the pinned Rust toolchain.",
    },
    DiagnosticDoc {
        code: "verify.no-device",
        level: Warning,
        summary: "The check needs a physical phone, which the verifier can't reach yet, so it is blocked.",
        fix: "Run the device check by hand and record its report; a device runner comes later.",
    },
];

/// Every documented diagnostic code: the SDK's and the command's, sorted.
pub fn diagnostic_catalog() -> Vec<DiagnosticDoc> {
    let mut all = tessryn_registry::diagnostic_catalog();
    all.extend_from_slice(DIAGNOSTICS);
    all.sort_by_key(|d| d.code);
    all
}

fn diag(code: &str, severity: Severity, message: impl Into<String>) -> Diagnostic {
    debug_assert!(
        diagnostic_catalog().iter().any(|d| d.code == code),
        "undocumented code {code}"
    );
    Diagnostic::new(
        DiagnosticCode::new(code).expect("valid code"),
        severity,
        message,
    )
}

/// What a command printed and how it exits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// Everything for standard output.
    pub stdout: String,
    /// The exit status.
    pub code: u8,
}

/// The exit status for an envelope status.
pub fn exit_code(status: Status) -> u8 {
    match status {
        Status::Ok => 0,
        Status::Error => 1,
        Status::Blocked => 3,
    }
}

/// How to print a reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// One JSON envelope.
    Json,
    /// Readable text, in the given colour mode.
    Text(ColorMode),
}

fn json_out<T: serde::Serialize>(e: &Envelope<T>) -> Output {
    match e.to_json() {
        Ok(stdout) => Output {
            stdout: stdout + "\n",
            code: exit_code(e.status),
        },
        Err(err) => Output {
            stdout: format!("{{\"error\":{:?}}}\n", err.to_string()),
            code: 1,
        },
    }
}

/// Prints `e` as JSON, or as text drawn by `view`.
fn emit<T: serde::Serialize>(
    e: &Envelope<T>,
    format: Format,
    view: impl FnOnce(&mut Painter),
) -> Output {
    match format {
        Format::Json => json_out(e),
        Format::Text(mode) => {
            let mut p = Painter::new(mode);
            view(&mut p);
            Output {
                stdout: p.finish(),
                code: exit_code(e.status),
            }
        }
    }
}

/// The context every command runs in.
#[derive(Debug, Clone)]
pub struct Ctx {
    /// The workspace root.
    pub workspace: PathBuf,
    /// The source revision, from git when available.
    pub revision: String,
    /// The host target triple.
    pub target: String,
    /// How to print.
    pub format: Format,
    /// Whether to write progress lines to stderr.
    pub progress: bool,
}

/// What the CLI knows about where it is printing. `main` reads it from the real
/// process; tests pass [`Terminal::default`], which is a pipe with no colour
/// settings, so their results don't depend on the shell that runs them.
#[derive(Clone, Debug, Default)]
pub struct Terminal {
    /// stdout is a terminal.
    pub stdout_is_terminal: bool,
    /// stderr is a terminal, so progress lines are shown.
    pub stderr_is_terminal: bool,
    /// The `NO_COLOR` variable.
    pub no_color: Option<String>,
    /// The `TERM` variable.
    pub term: Option<String>,
    /// The `COLORTERM` variable.
    pub colorterm: Option<String>,
}

impl Terminal {
    /// Reads the real process: its stdout and stderr, and the colour variables.
    pub fn detect() -> Self {
        let env = |k: &str| std::env::var(k).ok();
        Self {
            stdout_is_terminal: std::io::stdout().is_terminal(),
            stderr_is_terminal: std::io::stderr().is_terminal(),
            no_color: env("NO_COLOR"),
            term: env("TERM"),
            colorterm: env("COLORTERM"),
        }
    }
}

fn quick(program: &str, args: &[&str], dir: &Path) -> Option<String> {
    let o = process::run(program, args, dir, Duration::from_secs(30));
    o.success().then(|| o.stdout.trim().to_owned())
}

/// Finds the workspace at or above `start`.
pub fn find_workspace(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|d| {
            std::fs::read_to_string(d.join("Cargo.toml")).is_ok_and(|s| s.contains("[workspace]"))
        })
        .map(Path::to_path_buf)
}

impl Ctx {
    /// Reads the revision and host target for the workspace at `workspace`.
    pub fn new(workspace: PathBuf, format: Format) -> Self {
        let revision =
            quick("git", &["rev-parse", "HEAD"], &workspace).unwrap_or_else(|| "unknown".into());
        let target = quick("rustc", &["-vV"], &workspace)
            .and_then(|v| {
                v.lines()
                    .find_map(|l| l.strip_prefix("host: ").map(str::to_owned))
            })
            .unwrap_or_else(|| "unknown".into());
        Self {
            workspace,
            revision,
            target,
            format,
            progress: false,
        }
    }

    fn envelope(&self, command: &str, data: Value) -> Envelope<Value> {
        let mut e = Envelope::ok(command, &self.revision, &self.target, data);
        e.capabilities = vec![command.to_owned()];
        e
    }

    /// The header's right-hand context: short revision and target.
    fn context(&self) -> String {
        format!("{} · {}", short(&self.revision), self.target)
    }
}

fn short(revision: &str) -> &str {
    revision.get(..7).unwrap_or(revision)
}

fn cap(mut diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    if diagnostics.len() > MAX_DIAGNOSTICS {
        let dropped = diagnostics.len() - MAX_DIAGNOSTICS;
        diagnostics.truncate(MAX_DIAGNOSTICS);
        diagnostics.push(diag(
            "cli.output-truncated",
            Severity::Warning,
            format!("{dropped} more diagnostics were not sent"),
        ));
    }
    diagnostics
}

fn tail(s: &str, lines: usize) -> String {
    let all: Vec<&str> = s.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

fn status_mark(status: Status) -> Mark {
    match status {
        Status::Ok => Mark::Pass,
        Status::Error => Mark::Fail,
        Status::Blocked => Mark::Blocked,
    }
}

fn severity_mark(s: Severity) -> Mark {
    if s == Severity::Error {
        Mark::Fail
    } else {
        Mark::Warn
    }
}

/// Lists diagnostics: symbol, code, message, and the hint as a command to copy.
fn diagnostic_lines(p: &mut Painter, diagnostics: &[Diagnostic]) {
    for d in diagnostics {
        let m = severity_mark(d.severity);
        p.text("    ")
            .mark(m)
            .text(" ")
            .color(m.color(), d.code.as_str());
        if let Some(src) = &d.source {
            p.text("  ")
                .muted(&format!("{}:{}:{}", src.file, src.line, src.column));
        }
        p.nl().text("      ").text(&d.message).nl();
        if let Some(h) = &d.hint {
            p.text("      ")
                .color(palette::COMMAND, &format!("→ {h}"))
                .nl();
        }
    }
}

/// A reply that is only diagnostics, such as a refusal.
fn plain_view(
    p: &mut Painter,
    command: &str,
    context: &str,
    status: Status,
    diagnostics: &[Diagnostic],
    summary: &str,
) {
    p.header(command, context);
    diagnostic_lines(p, diagnostics);
    let m = status_mark(status);
    p.verdict(m, m.word(), summary);
}

// ----- doctor -----

struct Item {
    group: &'static str,
    id: String,
    label: &'static str,
    ok: bool,
    required: bool,
    found: Option<String>,
    expected: Option<String>,
    fix: Option<String>,
    code: &'static str,
    message: String,
}

/// Looks for an installed NDK in the usual SDK folders, newest version first.
fn find_ndk() -> Option<PathBuf> {
    newest_ndk(&sdk_roots())
}

/// Where Android SDKs usually live: the SDK variables first, then the default folders.
fn sdk_roots() -> Vec<PathBuf> {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut roots: Vec<PathBuf> = ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .map(PathBuf::from)
        .collect();
    roots.push(PathBuf::from(&home).join("Library/Android/sdk"));
    roots.push(PathBuf::from("/Users/Shared/Android/sdk"));
    roots.push(PathBuf::from(&home).join("Android/Sdk"));
    roots
}

/// The newest version folder under the first root with an `ndk` folder that has one.
fn newest_ndk(roots: &[PathBuf]) -> Option<PathBuf> {
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root.join("ndk")) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        let key = |p: &PathBuf| -> Vec<u64> {
            p.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .split('.')
                .map(|n| n.parse().unwrap_or(0))
                .collect()
        };
        versions.sort_by_key(key);
        if let Some(newest) = versions.pop() {
            return Some(newest);
        }
    }
    None
}

/// Whether `rustup target list --installed` lists `target`.
fn has_target(installed: &str, target: &str) -> bool {
    installed.lines().any(|l| l.trim() == target)
}

/// The fix and message for a missing NDK: point at one that's installed when there
/// is one. Only used when `ANDROID_NDK_HOME` isn't set to a folder.
fn ndk_advice(set: bool, found: Option<&Path>) -> (String, String) {
    match (set, found) {
        (false, Some(path)) => (
            format!("export ANDROID_NDK_HOME={}", path.display()),
            format!(
                "an NDK is installed at {} but ANDROID_NDK_HOME isn't set",
                path.display()
            ),
        ),
        _ => (
            "install the NDK with Android Studio's SDK Manager, then set ANDROID_NDK_HOME".into(),
            "no Android NDK found".into(),
        ),
    }
}

/// The Xcode item. iOS builds need a Mac, so elsewhere it's missing and its fix
/// says so.
fn xcode_item(on_mac: bool, found: Option<String>) -> Item {
    let (fix, code, message) = if on_mac {
        (
            "xcode-select --install",
            "doctor.missing-xcode",
            "Xcode's command-line tools weren't found",
        )
    } else {
        (
            "build for iOS on a Mac with Xcode installed",
            "doctor.unsupported-host",
            "iOS builds need a Mac",
        )
    };
    Item {
        group: "iOS",
        id: "xcode".into(),
        label: "Xcode",
        ok: found.is_some(),
        required: false,
        found,
        expected: None,
        fix: Some(fix.into()),
        code,
        message: message.into(),
    }
}

/// Progress lines go to stderr only for people: in text mode, to a terminal.
fn shows_progress(format: Format, terminal: &Terminal) -> bool {
    format != Format::Json && terminal.stderr_is_terminal
}

/// `tessryn doctor`: checks the toolchain and mobile build tools, changing nothing.
pub fn doctor(ctx: &Ctx) -> Output {
    let mut items: Vec<Item> = Vec::new();
    let pinned = std::fs::read_to_string(ctx.workspace.join("rust-toolchain.toml"))
        .ok()
        .and_then(|t| {
            t.lines().find_map(|l| {
                l.trim()
                    .strip_prefix("channel = ")
                    .map(|v| v.trim_matches('"').to_owned())
            })
        });
    let rustc = quick("rustc", &["--version"], &ctx.workspace);
    let rustc_ok = match (&rustc, &pinned) {
        (Some(v), Some(p)) => v.split_whitespace().nth(1) == Some(p.as_str()),
        (Some(_), None) => true,
        (None, _) => false,
    };
    items.push(Item {
        group: "Toolchain",
        id: "rustc".into(),
        label: "rustc",
        ok: rustc_ok,
        required: true,
        found: rustc.clone(),
        expected: pinned.clone(),
        fix: pinned
            .as_ref()
            .map(|p| format!("rustup toolchain install {p}")),
        code: if rustc.is_some() {
            "doctor.toolchain-mismatch"
        } else {
            "doctor.missing-tool"
        },
        message: format!(
            "rustc is {}, the workspace pins {}",
            rustc.as_deref().unwrap_or("not installed"),
            pinned.as_deref().unwrap_or("nothing")
        ),
    });
    let cargo = quick("cargo", &["--version"], &ctx.workspace);
    items.push(Item {
        group: "Toolchain",
        id: "cargo".into(),
        label: "cargo",
        ok: cargo.is_some(),
        required: true,
        found: cargo,
        expected: None,
        fix: Some("install Rust with rustup: https://rustup.rs".into()),
        code: "doctor.missing-tool",
        message: "cargo can't run".into(),
    });

    let installed =
        quick("rustup", &["target", "list", "--installed"], &ctx.workspace).unwrap_or_default();
    let mut target = |group: &'static str, label: &'static str, t: &str| {
        let ok = has_target(&installed, t);
        items.push(Item {
            group,
            id: format!("target:{t}"),
            label,
            ok,
            required: false,
            found: ok.then(|| t.to_owned()),
            expected: Some(t.to_owned()),
            fix: Some(format!("rustup target add {t}")),
            code: "doctor.missing-target",
            message: format!("the {t} Rust target isn't installed"),
        });
    };
    target("Android", "Rust target", "aarch64-linux-android");
    target("iOS", "Rust target", "aarch64-apple-ios");
    target("iOS", "Simulator", "aarch64-apple-ios-sim");

    let set = ["ANDROID_NDK_HOME", "ANDROID_NDK_ROOT"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|p| Path::new(p).is_dir()));
    let (fix, message) = ndk_advice(set.is_some(), find_ndk().as_deref());
    items.push(Item {
        group: "Android",
        id: "android-ndk".into(),
        label: "NDK",
        ok: set.is_some(),
        required: false,
        found: set.clone(),
        expected: None,
        fix: Some(fix),
        code: "doctor.missing-ndk",
        message,
    });
    let on_mac = cfg!(target_os = "macos");
    let xcode = on_mac
        .then(|| quick("xcode-select", &["-p"], &ctx.workspace))
        .flatten();
    items.push(xcode_item(on_mac, xcode));

    doctor_report(ctx, &items)
}

/// The `doctor` reply for the items it found.
fn doctor_report(ctx: &Ctx, items: &[Item]) -> Output {
    let required_failed = items.iter().any(|i| i.required && !i.ok);
    let missing = items.iter().filter(|i| !i.required && !i.ok).count();
    let mut e = ctx.envelope(
        "doctor",
        json!({ "items": items.iter().map(|i| json!({
            "id": i.id, "group": i.group.to_lowercase(), "status": if i.ok { "ok" } else { "missing" }, "required": i.required,
            "found": i.found, "expected": i.expected, "fix": if i.ok { None } else { i.fix.clone() },
        })).collect::<Vec<_>>() }),
    );
    e.status = if required_failed {
        Status::Error
    } else if missing > 0 {
        Status::Blocked
    } else {
        Status::Ok
    };
    e.diagnostics = items
        .iter()
        .filter(|i| !i.ok)
        .map(|i| {
            let mut d = diag(
                i.code,
                if i.required {
                    Severity::Error
                } else {
                    Severity::Warning
                },
                i.message.clone(),
            );
            d.hint = i.fix.clone();
            d
        })
        .collect();

    let status = e.status;
    emit(&e, ctx.format, |p| {
        p.header("doctor", &ctx.context());
        for group in ["Toolchain", "Android", "iOS"] {
            p.section(group);
            for i in items.iter().filter(|i| i.group == group) {
                let m = if i.ok {
                    Mark::Pass
                } else if i.required {
                    Mark::Fail
                } else {
                    Mark::Blocked
                };
                p.text("    ").mark(m).text(" ").padded(None, i.label, 13);
                match (&i.found, &i.expected) {
                    (Some(f), Some(x)) if i.id == "rustc" => {
                        p.text(f).muted(&format!("  (pinned {x})"))
                    }
                    (Some(f), _) => p.text(f),
                    (None, Some(x)) => p.color(m.color(), &format!("{x} not installed")),
                    (None, None) => p.color(m.color(), &i.message),
                };
                p.nl();
                if let Some(fix) = i.fix.as_ref().filter(|_| !i.ok) {
                    p.text("                    ")
                        .color(palette::COMMAND, &format!("→ {fix}"))
                        .nl();
                }
            }
            p.nl();
        }
        match status {
            Status::Ok => p.verdict(
                Mark::Pass,
                "ready",
                "Everything needed to build for Android and iOS is installed.",
            ),
            Status::Blocked => p.verdict(
                Mark::Blocked,
                "blocked",
                &format!(
                    "Desktop builds work. {missing} mobile {} missing.",
                    if missing == 1 { "item is" } else { "items are" }
                ),
            ),
            Status::Error => p.verdict(
                Mark::Fail,
                "not ready",
                "The Rust toolchain needs fixing before anything builds.",
            ),
        };
    })
}

// ----- components and diagnostics -----

/// `tessryn components`: the registry of public components.
pub fn components(ctx: &Ctx) -> Output {
    let e = tessryn_registry::registry_reply("components", &ctx.revision, &ctx.target);
    let comps: Vec<Value> = e
        .data
        .get("components")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let (status, diagnostics) = (e.status, e.diagnostics.clone());
    emit(&e, ctx.format, |p| {
        p.header("components", &ctx.context());
        if status != Status::Ok {
            diagnostic_lines(p, &diagnostics);
            p.verdict(Mark::Fail, "invalid", "The registry breaks its own rules.");
            return;
        }
        if comps.is_empty() {
            p.text("    ")
                .muted("No public components yet. They arrive with the MVP widgets (B10).")
                .nl();
        }
        for c in &comps {
            let id = c["id"].as_str().unwrap_or_default();
            p.text("    ")
                .padded(Some(palette::HEADING), id, 34)
                .muted(c["stability"].as_str().unwrap_or_default())
                .nl();
            p.text("      ")
                .text(c["summary"].as_str().unwrap_or_default())
                .nl();
            let n = |k: &str| c[k].as_array().map_or(0, Vec::len);
            p.text("      ")
                .muted(&format!(
                    "{} props · {} events · {}",
                    n("props"),
                    n("events"),
                    c["platforms"]
                        .as_array()
                        .map(|a| a
                            .iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(", "))
                        .unwrap_or_default()
                ))
                .nl();
        }
        p.verdict(
            Mark::Pass,
            "ok",
            &format!("{} public components", comps.len()),
        );
    })
}

/// `tessryn diagnostics`: every documented code, as JSON, text or, with `markdown`, the
/// text of `docs/diagnostics.md`.
pub fn diagnostics(ctx: &Ctx, markdown: bool) -> Output {
    let docs = diagnostic_catalog();
    if markdown {
        return Output {
            stdout: tessryn_registry::diagnostics_markdown(&docs),
            code: 0,
        };
    }
    let list: Vec<Value> =
        docs.iter().map(|d| json!({ "code": d.code, "level": d.level.as_str(), "summary": d.summary, "fix": d.fix })).collect();
    let e = ctx.envelope("diagnostics", json!({ "diagnostics": list }));
    emit(&e, ctx.format, |p| {
        p.header("diagnostics", &ctx.context());
        let mut namespace = "";
        for d in &docs {
            let ns = d.code.split('.').next().unwrap_or_default();
            if ns != namespace {
                if !namespace.is_empty() {
                    p.nl();
                }
                namespace = ns;
                p.section(ns);
            }
            let m = if d.level == tessryn_types::DiagnosticLevel::Error {
                Mark::Fail
            } else {
                Mark::Warn
            };
            p.text("    ")
                .mark(m)
                .text(" ")
                .color(m.color(), d.code)
                .nl();
            p.text("      ").text(d.summary).nl();
            p.text("      ").muted(&format!("→ {}", d.fix)).nl();
        }
        p.verdict(
            Mark::Pass,
            "ok",
            &format!("{} documented codes", docs.len()),
        );
    })
}

// ----- check and test -----

/// `tessryn check`: `cargo check` on the workspace, with compiler messages as diagnostics.
pub fn check(ctx: &Ctx, timeout: Duration) -> Output {
    if ctx.progress {
        eprintln!("  checking the workspace…");
    }
    let o = process::run(
        "cargo",
        &[
            "check",
            "--workspace",
            "--all-targets",
            "--locked",
            "--message-format=json",
        ],
        &ctx.workspace,
        timeout,
    );
    check_report(ctx, &o)
}

/// The `check` reply for a finished `cargo check --message-format=json` run.
fn check_report(ctx: &Ctx, o: &Outcome) -> Output {
    let mut diagnostics = diagnostics_from_cargo(&o.stdout, Some(&ctx.workspace.to_string_lossy()));
    let errors = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let warnings = diagnostics.len() - errors;
    if o.timed_out {
        diagnostics.push(diag(
            "cli.timeout",
            Severity::Error,
            "cargo check was stopped at its time limit",
        ));
    } else if !o.success() && errors == 0 {
        let why = o.spawn_error.clone().unwrap_or_else(|| tail(&o.stderr, 20));
        diagnostics.push(diag(
            "cli.command-failed",
            Severity::Error,
            format!("cargo check failed: {why}"),
        ));
    }
    let mut e = ctx.envelope("check", json!({ "errors": errors, "warnings": warnings }));
    if !o.success() || errors > 0 {
        e.status = Status::Error;
    }
    e.diagnostics = cap(diagnostics);
    let (status, shown) = (e.status, e.diagnostics.clone());
    emit(&e, ctx.format, |p| {
        p.header("check", &ctx.context());
        diagnostic_lines(p, &shown);
        let counts = format!(
            "{errors} {} · {warnings} {}",
            if errors == 1 { "error" } else { "errors" },
            if warnings == 1 { "warning" } else { "warnings" }
        );
        match status {
            Status::Ok => p.verdict(Mark::Pass, "compiles", &counts),
            _ => p.verdict(Mark::Fail, "doesn't compile", &counts),
        };
    })
}

/// Totals from libtest's `test result:` lines and the names of failed tests.
pub fn parse_test_output(stdout: &str) -> (usize, usize, usize, Vec<String>) {
    let (mut passed, mut failed, mut ignored) = (0, 0, 0);
    let mut failures = Vec::new();
    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("test result: ") {
            for part in rest.split(';') {
                let mut words = part.split_whitespace().rev();
                let (Some(label), Some(n)) = (words.next(), words.next()) else {
                    continue;
                };
                let n: usize = n.parse().unwrap_or(0);
                match label {
                    "passed" => passed += n,
                    "failed" => failed += n,
                    "ignored" => ignored += n,
                    _ => {}
                }
            }
        } else if let Some(name) = line
            .strip_prefix("test ")
            .and_then(|r| r.strip_suffix(" ... FAILED"))
        {
            failures.push(name.to_owned());
        }
    }
    (passed, failed, ignored, failures)
}

/// `tessryn test`: every workspace test, with totals and the failing test names.
pub fn test(ctx: &Ctx, timeout: Duration) -> Output {
    if ctx.progress {
        eprintln!("  running every workspace test…");
    }
    let o = process::run(
        "cargo",
        &["test", "--workspace", "--locked", "--no-fail-fast"],
        &ctx.workspace,
        timeout,
    );
    test_report(ctx, &o)
}

/// The `test` reply for a finished `cargo test` run.
fn test_report(ctx: &Ctx, o: &Outcome) -> Output {
    let (passed, failed, ignored, failures) = parse_test_output(&o.stdout);
    let mut diagnostics = Vec::new();
    if o.timed_out {
        diagnostics.push(diag(
            "cli.timeout",
            Severity::Error,
            "cargo test was stopped at its time limit",
        ));
    } else if failed > 0 {
        diagnostics.push(diag(
            "cli.tests-failed",
            Severity::Error,
            format!("{failed} tests failed"),
        ));
    } else if !o.success() {
        let why = o.spawn_error.clone().unwrap_or_else(|| tail(&o.stderr, 20));
        diagnostics.push(diag(
            "cli.command-failed",
            Severity::Error,
            format!("cargo test failed: {why}"),
        ));
    }
    let mut e = ctx.envelope(
        "test",
        json!({ "passed": passed, "failed": failed, "ignored": ignored, "failures": failures }),
    );
    if !o.success() || failed > 0 {
        e.status = Status::Error;
    }
    e.diagnostics = diagnostics;
    let (status, shown) = (e.status, e.diagnostics.clone());
    emit(&e, ctx.format, |p| {
        p.header("test", &ctx.context());
        if !failures.is_empty() {
            p.section("Failed");
            for f in &failures {
                p.text("    ").mark(Mark::Fail).text(" ").text(f).nl();
            }
            p.nl();
        }
        if status != Status::Ok && failures.is_empty() {
            diagnostic_lines(p, &shown);
        }
        p.text("  ")
            .bar(
                &[
                    (Mark::Pass, passed),
                    (Mark::Fail, failed),
                    (Mark::NotRun, ignored),
                ],
                40,
            )
            .nl();
        let counts = format!("{passed} passed · {failed} failed · {ignored} ignored");
        match status {
            Status::Ok => p.verdict(Mark::Pass, "pass", &counts),
            _ => p.verdict(Mark::Fail, "fail", &counts),
        };
    })
}

/// `tessryn inspect`: blocked until there is a debug transport to a running app.
pub fn inspect(ctx: &Ctx) -> Output {
    let mut e = ctx.envelope("inspect", Value::Null);
    e.status = Status::Blocked;
    e.diagnostics = vec![diag(
        "cli.no-transport",
        Severity::Warning,
        "live inspection needs the debug transport, which doesn't exist yet",
    )];
    let shown = e.diagnostics.clone();
    emit(&e, ctx.format, |p| {
        plain_view(
            p,
            "inspect",
            &ctx.context(),
            Status::Blocked,
            &shown,
            "No running app to connect to yet. Headless tests can use the inspector today.",
        );
    })
}

// ----- verify -----

/// Whether `path` in the workspace matches the committed version.
fn committed(ctx: &Ctx, path: &str) -> bool {
    let tracked = process::run(
        "git",
        &["ls-files", "--error-unmatch", path],
        &ctx.workspace,
        Duration::from_secs(30),
    )
    .success();
    tracked
        && process::run(
            "git",
            &["diff", "--quiet", "HEAD", "--", path],
            &ctx.workspace,
            Duration::from_secs(30),
        )
        .success()
}

fn verdict_mark(v: Verdict) -> Mark {
    match v {
        Verdict::Pass => Mark::Pass,
        Verdict::Fail => Mark::Fail,
        Verdict::Blocked => Mark::Blocked,
        Verdict::NotRun => Mark::NotRun,
    }
}

/// `tessryn verify`: runs the acceptance manifest and reports one verdict per requirement.
pub fn verify(
    ctx: &Ctx,
    manifest_path: &str,
    require_committed: bool,
    runner: &dyn verify::Runner,
) -> Output {
    let fail = |code: &str, message: String| {
        let mut e = ctx.envelope("verify", Value::Null);
        e.status = Status::Error;
        e.diagnostics = vec![diag(code, Severity::Error, message)];
        let shown = e.diagnostics.clone();
        emit(&e, ctx.format, |p| {
            plain_view(
                p,
                "verify",
                &ctx.context(),
                Status::Error,
                &shown,
                "Nothing was checked.",
            )
        })
    };
    let bytes = match std::fs::read(ctx.workspace.join(manifest_path)) {
        Ok(b) => b,
        Err(e) => {
            return fail(
                "verify.bad-manifest",
                format!("can't read {manifest_path}: {e}"),
            );
        }
    };
    let manifest = match verify::Manifest::parse(&String::from_utf8_lossy(&bytes)) {
        Ok(m) => m,
        Err(e) => return fail("verify.bad-manifest", format!("{manifest_path}: {}", e.0)),
    };
    let manifest_committed = committed(ctx, manifest_path);
    if require_committed && !manifest_committed {
        return fail(
            "verify.manifest-modified",
            format!(
                "{manifest_path} differs from the committed version and --require-committed is set"
            ),
        );
    }
    let provenance = Provenance {
        manifest: manifest_path.to_owned(),
        manifest_sha256: sha256::sha256_hex(&bytes),
        manifest_committed,
        source_revision: ctx.revision.clone(),
        source_dirty: quick("git", &["status", "--porcelain"], &ctx.workspace)
            .is_none_or(|s| !s.is_empty()),
        toolchain: quick("rustc", &["--version"], &ctx.workspace)
            .unwrap_or_else(|| "unknown".into()),
    };
    let log_dir = ctx.workspace.join("target/tessryn-verify");
    let live = ctx.progress;
    let (results, diagnostics) =
        verify::verify_with_progress(&manifest, runner, &log_dir, &mut |i, total, id| {
            if live {
                eprint!("\r\x1b[2K  checking {id}  ({}/{total})", i + 1);
            }
        });
    if live {
        eprint!("\r\x1b[2K");
    }
    let e = verify::reply("verify", &ctx.target, provenance, results, diagnostics);
    let report = e.data.clone();
    let (status, all) = (e.status, e.diagnostics.clone());
    emit(&e, ctx.format, |p| {
        let pv = &report.provenance;
        let dirty = if pv.source_dirty {
            " (uncommitted changes)"
        } else {
            ""
        };
        p.header(
            "verify",
            &format!(
                "{}{dirty} · {}",
                short(&pv.source_revision),
                pv.toolchain.split(" (").next().unwrap_or("")
            ),
        );
        let mut gates: Vec<&str> = Vec::new();
        for r in &manifest.requirements {
            if !gates.contains(&r.gate.as_str()) {
                gates.push(&r.gate);
            }
        }
        for gate in gates {
            p.section(gate);
            for req in manifest.requirements.iter().filter(|r| r.gate == gate) {
                let Some(result) = report.results.iter().find(|x| x.requirement_id == req.id)
                else {
                    continue;
                };
                let m = verdict_mark(result.status);
                p.text("    ")
                    .mark(m)
                    .text(" ")
                    .padded(Some(palette::HEADING), &req.id, 24);
                if result.status != Verdict::Pass {
                    p.padded(Some(m.color()), m.word(), 9);
                }
                p.text(&req.title).nl();
                for d in all.iter().filter(|d| {
                    d.details.get("requirement_id").and_then(Value::as_str) == Some(req.id.as_str())
                }) {
                    let why = d
                        .message
                        .strip_prefix(&format!("{}: ", req.id))
                        .unwrap_or(&d.message);
                    p.text("                                ").muted(why).nl();
                }
            }
            p.nl();
        }
        p.rule();
        let s = report.summary;
        p.text("  ")
            .bar(
                &[
                    (Mark::Pass, s.pass),
                    (Mark::Fail, s.fail),
                    (Mark::Blocked, s.blocked),
                    (Mark::NotRun, s.not_run),
                ],
                40,
            )
            .nl();
        p.text("  ")
            .bold(palette::PASS, &s.pass.to_string())
            .text(" passed · ")
            .bold(palette::FAIL, &s.fail.to_string())
            .text(" failed · ");
        p.bold(palette::BLOCKED, &s.blocked.to_string())
            .text(" blocked · ")
            .bold(palette::NOT_RUN, &s.not_run.to_string())
            .text(" not run")
            .nl()
            .nl();
        p.text("  ")
            .padded(None, "manifest", 10)
            .text(&pv.manifest)
            .muted(&format!("  sha256 {}…", &pv.manifest_sha256[..12]));
        if pv.manifest_committed {
            p.text("  ").mark(Mark::Pass).muted(" committed").nl();
        } else {
            p.text("  ")
                .mark(Mark::Warn)
                .color(palette::BLOCKED, " not committed")
                .nl();
        }
        p.text("  ")
            .padded(None, "logs", 10)
            .muted("target/tessryn-verify/")
            .nl();
        let general: Vec<Diagnostic> = all
            .iter()
            .filter(|d| d.details.get("requirement_id").is_none())
            .cloned()
            .collect();
        if !general.is_empty() {
            p.nl();
            diagnostic_lines(p, &general);
        }
        match status {
            Status::Ok => p.verdict(
                Mark::Pass,
                "pass",
                "Every requirement passed with evidence.",
            ),
            Status::Error => p.verdict(Mark::Fail, "fail", "At least one requirement failed."),
            Status::Blocked => p.verdict(
                Mark::Blocked,
                "blocked",
                "Nothing failed, but some requirements couldn't run. Only a pass counts.",
            ),
        };
    })
}

// ----- arguments -----

/// The help text.
pub const USAGE: &str = "usage: tessryn <command> [options]

commands:
  doctor                   check the Rust toolchain and mobile build tools
  components               the registry of public components
  diagnostics [--markdown] every diagnostic code
  check                    cargo check, with compiler messages as diagnostics
  test                     every workspace test, with totals
  inspect                  live inspection (blocked: no debug transport yet)
  verify [--manifest PATH] [--require-committed]
                           run the acceptance manifest

options:
  --json                   print one JSON envelope instead of text, for tools and agents
  --color auto|always|never
                           colour text output (auto: only on a terminal, off with NO_COLOR)
  --timeout-secs N         time limit for check and test (default 1800)

Exit status: 0 ok, 1 error, 2 bad arguments, 3 blocked.";

fn help(mode: ColorMode) -> String {
    let mut p = Painter::new(mode);
    p.nl()
        .text("  ")
        .bold(palette::BRAND, "tessryn")
        .muted("  build, inspect and verify Tessryn apps")
        .nl()
        .nl();
    for line in USAGE.lines() {
        if line.ends_with(':') {
            p.text("  ").bold(palette::HEADING, line).nl();
        } else if let Some(rest) = line.strip_prefix("  ") {
            let (name, desc) = rest.split_at(rest.find("  ").unwrap_or(rest.len()));
            p.text("    ")
                .color(palette::COMMAND, name)
                .muted(desc)
                .nl();
        } else {
            p.text("  ").text(line).nl();
        }
    }
    p.finish()
}

/// Runs a command from its arguments (without the program name). Colour follows
/// `--color`, then whether stdout is a terminal and `NO_COLOR`, as `terminal` says.
pub fn run(args: &[String], cwd: &Path, terminal: &Terminal) -> Output {
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let has = |name: &str| args.iter().any(|a| a == name);
    let json_mode = has("--json");
    let color = color_mode(
        flag("--color").as_deref(),
        terminal.stdout_is_terminal,
        terminal.no_color.as_deref(),
        terminal.term.as_deref(),
        terminal.colorterm.as_deref(),
    );
    let format = match (&color, json_mode) {
        (_, true) => Format::Json,
        (Ok(mode), false) => Format::Text(*mode),
        (Err(_), false) => Format::Text(ColorMode::Never),
    };
    let bad = |message: String| {
        let mut e = Envelope::ok("cli", "unknown", "unknown", Value::Null);
        e.status = Status::Error;
        e.diagnostics
            .push(diag("cli.bad-arguments", Severity::Error, message.clone()));
        let out = emit(&e, format, |p| {
            p.nl()
                .text("  ")
                .mark(Mark::Fail)
                .text(" ")
                .bold(palette::FAIL, "error")
                .text("  ")
                .text(&message)
                .nl();
        });
        let stdout = match format {
            Format::Json => out.stdout,
            Format::Text(mode) => out.stdout + &help(mode),
        };
        Output { stdout, code: 2 }
    };
    if let Err(message) = &color {
        return bad(message.clone());
    }
    let known = [
        "--json",
        "--markdown",
        "--require-committed",
        "--manifest",
        "--timeout-secs",
        "--color",
    ];
    let mut i = 1;
    while i < args.len() {
        let a = args[i].as_str();
        if !known.contains(&a) {
            return bad(format!("unknown option {a:?}"));
        }
        i += if matches!(a, "--manifest" | "--timeout-secs" | "--color") {
            2
        } else {
            1
        };
    }
    let timeout = match flag("--timeout-secs").map(|s| s.parse::<u64>()) {
        None => Duration::from_secs(1800),
        Some(Ok(n)) if n > 0 => Duration::from_secs(n),
        Some(_) => return bad("--timeout-secs needs a positive number".into()),
    };
    let Some(command) = args.first().map(String::as_str) else {
        return bad("no command given".into());
    };
    if matches!(command, "help" | "--help" | "-h") {
        let mode = if let Format::Text(m) = format {
            m
        } else {
            ColorMode::Never
        };
        return Output {
            stdout: help(mode),
            code: 0,
        };
    }
    let Some(workspace) = find_workspace(cwd) else {
        let mut e = Envelope::ok(command, "unknown", "unknown", Value::Null);
        e.status = Status::Error;
        e.diagnostics.push(diag(
            "cli.no-workspace",
            Severity::Error,
            format!("no Cargo workspace at or above {}", cwd.display()),
        ));
        let shown = e.diagnostics.clone();
        return emit(&e, format, |p| {
            plain_view(
                p,
                command,
                "",
                Status::Error,
                &shown,
                "Run tessryn inside a Tessryn workspace.",
            )
        });
    };
    let mut ctx = Ctx::new(workspace.clone(), format);
    ctx.progress = shows_progress(format, terminal);
    match command {
        "doctor" => doctor(&ctx),
        "components" => components(&ctx),
        "diagnostics" => diagnostics(&ctx, has("--markdown")),
        "check" => check(&ctx, timeout),
        "test" => test(&ctx, timeout),
        "inspect" => inspect(&ctx),
        "verify" => {
            let manifest = flag("--manifest").unwrap_or_else(|| verify::MANIFEST_PATH.into());
            verify(
                &ctx,
                &manifest,
                has("--require-committed"),
                &verify::CargoRunner { workspace },
            )
        }
        other => bad(format!("unknown command {other:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_in(workspace: PathBuf, format: Format) -> Ctx {
        Ctx {
            workspace,
            revision: "0123456789abcdef".into(),
            target: "test-target".into(),
            format,
            progress: false,
        }
    }

    fn text_ctx() -> Ctx {
        ctx_in(PathBuf::from("."), Format::Text(ColorMode::Never))
    }

    fn json(out: &Output) -> Envelope<Value> {
        serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.stdout))
    }

    fn codes(e: &Envelope<Value>) -> Vec<&str> {
        e.diagnostics.iter().map(|d| d.code.as_str()).collect()
    }

    fn outcome(code: Option<i32>, stdout: &str, stderr: &str) -> Outcome {
        Outcome {
            code,
            stdout: stdout.into(),
            stderr: stderr.into(),
            ..Outcome::default()
        }
    }

    /// A new folder under the system temp folder, empty.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tessryn-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn git(dir: &Path, args: &[&str]) {
        let mut all = vec![
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
        ];
        all.extend_from_slice(args);
        let o = process::run("git", &all, dir, Duration::from_secs(30));
        assert!(o.success(), "git {args:?}: {o:?}");
    }

    #[test]
    fn small_text_helpers() {
        assert_eq!(short("0123456789abcdef"), "0123456");
        assert_eq!(short("abc"), "abc");
        assert_eq!(tail("a\nb\nc", 2), "b\nc");
        assert_eq!(tail("a", 5), "a");
        assert_eq!(text_ctx().context(), "0123456 · test-target");
        assert_eq!(severity_mark(Severity::Error), Mark::Fail);
        assert_eq!(severity_mark(Severity::Warning), Mark::Warn);
    }

    #[test]
    fn at_most_max_diagnostics_are_sent_with_a_note_for_the_rest() {
        let many = |n: usize| {
            (0..n)
                .map(|_| diag("cli.timeout", Severity::Error, "x"))
                .collect()
        };
        let exact = cap(many(MAX_DIAGNOSTICS));
        assert_eq!(exact.len(), MAX_DIAGNOSTICS, "nothing dropped, so no note");
        let over = cap(many(MAX_DIAGNOSTICS + 3));
        assert_eq!(over.len(), MAX_DIAGNOSTICS + 1);
        let note = over.last().unwrap();
        assert_eq!(note.code.as_str(), "cli.output-truncated");
        assert_eq!(note.message, "3 more diagnostics were not sent");
    }

    #[test]
    fn progress_shows_only_in_text_mode_on_a_terminal() {
        let tty = Terminal {
            stderr_is_terminal: true,
            ..Terminal::default()
        };
        let text = Format::Text(ColorMode::Never);
        assert!(shows_progress(text, &tty));
        assert!(!shows_progress(Format::Json, &tty));
        assert!(!shows_progress(text, &Terminal::default()));
    }

    #[test]
    fn targets_match_whole_lines() {
        let installed = "aarch64-apple-darwin\n  aarch64-linux-android  \n";
        assert!(has_target(installed, "aarch64-linux-android"));
        assert!(!has_target(installed, "aarch64-linux"));
    }

    #[test]
    fn a_found_ndk_gives_its_export_line_only_when_the_variable_is_unset() {
        let path = Path::new("/sdk/ndk/29.0.1");
        let (fix, message) = ndk_advice(false, Some(path));
        assert_eq!(fix, "export ANDROID_NDK_HOME=/sdk/ndk/29.0.1");
        assert!(message.contains("/sdk/ndk/29.0.1"), "{message}");
        assert_eq!(ndk_advice(false, None).1, "no Android NDK found");
    }

    #[test]
    fn the_newest_ndk_version_wins() {
        let empty = scratch("ndk-empty");
        let sdk = scratch("ndk-sdk");
        for v in ["9.1.0", "25.2.9519653", "25.10.0"] {
            std::fs::create_dir_all(sdk.join("ndk").join(v)).unwrap();
        }
        std::fs::write(sdk.join("ndk/99.0.0"), "a file, not a version folder").unwrap();
        assert_eq!(
            newest_ndk(&[empty.clone(), sdk.clone()]),
            Some(sdk.join("ndk/25.10.0")),
            "compared as numbers, skipping roots with no ndk folder"
        );
        assert_eq!(newest_ndk(&[empty]), None);
        assert!(sdk_roots().contains(&PathBuf::from("/Users/Shared/Android/sdk")));
    }

    #[test]
    fn xcode_is_missing_with_a_fix_on_and_off_a_mac() {
        let off = xcode_item(false, None);
        assert!(!off.ok);
        assert_eq!(off.code, "doctor.unsupported-host");
        assert_eq!(
            off.fix.as_deref(),
            Some("build for iOS on a Mac with Xcode installed")
        );
        let missing = xcode_item(true, None);
        assert_eq!((missing.ok, missing.code), (false, "doctor.missing-xcode"));
        assert_eq!(missing.fix.as_deref(), Some("xcode-select --install"));
        let found = xcode_item(true, Some("/Applications/Xcode.app".into()));
        assert!(found.ok && found.found.is_some());

        // Off a Mac, the reply still offers a fix for the missing item.
        let e = json(&doctor_report(&ctx_in(".".into(), Format::Json), &[off]));
        assert_eq!(
            e.data["items"][0]["fix"],
            "build for iOS on a Mac with Xcode installed"
        );
        assert_eq!(
            e.diagnostics[0].hint.as_deref(),
            Some("build for iOS on a Mac with Xcode installed")
        );
    }

    fn item(group: &'static str, id: &str, ok: bool, required: bool) -> Item {
        Item {
            group,
            id: id.into(),
            label: if id == "rustc" { "rustc" } else { "thing" },
            ok,
            required,
            found: ok.then(|| format!("{id} 1.0")),
            expected: Some("1.0".into()),
            fix: Some(format!("install {id}")),
            code: "doctor.missing-tool",
            message: format!("{id} is missing"),
        }
    }

    #[test]
    fn doctor_status_follows_required_and_optional_items() {
        let run = |items: &[Item]| json(&doctor_report(&ctx_in(".".into(), Format::Json), items));
        let all_ok = [
            item("Toolchain", "rustc", true, true),
            item("Android", "ndk", true, false),
        ];
        let e = run(&all_ok);
        assert_eq!(e.status, Status::Ok);
        assert!(e.diagnostics.is_empty());
        assert!(
            e.data["items"]
                .as_array()
                .unwrap()
                .iter()
                .all(|i| i["fix"].is_null())
        );

        let e = run(&[
            item("Toolchain", "rustc", true, true),
            item("Android", "ndk", false, false),
        ]);
        assert_eq!(e.status, Status::Blocked);
        assert_eq!(e.diagnostics[0].severity, Severity::Warning);
        assert_eq!(e.data["items"][1]["fix"], "install ndk");

        let e = run(&[
            item("Toolchain", "rustc", false, true),
            item("Android", "ndk", true, false),
        ]);
        assert_eq!(e.status, Status::Error);
        assert_eq!(e.diagnostics[0].severity, Severity::Error);
        assert_eq!(e.diagnostics[0].hint.as_deref(), Some("install rustc"));
    }

    #[test]
    fn doctor_text_groups_items_and_shows_the_pin_only_for_rustc() {
        let items = [
            item("Android", "ndk", true, false),
            item("Toolchain", "rustc", true, true),
            item("iOS", "xcode", false, false),
        ];
        let text = doctor_report(&text_ctx(), &items).stdout;
        let at = |s: &str| {
            text.find(s)
                .unwrap_or_else(|| panic!("no {s:?} in\n{text}"))
        };
        assert!(at("Toolchain") < at("rustc 1.0") && at("rustc 1.0") < at("Android"));
        assert!(at("Android") < at("ndk 1.0") && at("ndk 1.0") < at("iOS"));
        assert!(text.contains("rustc 1.0  (pinned 1.0)"), "{text}");
        assert_eq!(text.matches("(pinned").count(), 1, "{text}");
        assert!(text.contains("1.0 not installed") && text.contains("→ install xcode"));
        assert!(
            !text.contains("→ install ndk"),
            "no fix for an item that's ok"
        );
        assert!(text.contains("1 mobile item is missing"), "{text}");
    }

    fn compiler_error() -> String {
        json!({
            "reason": "compiler-message",
            "message": {
                "level": "error", "message": "mismatched types", "code": {"code": "E0308"},
                "spans": [{"file_name": "src/a.rs", "is_primary": true, "line_start": 3, "column_start": 7}],
                "children": []
            }
        })
        .to_string()
    }

    #[test]
    fn check_counts_errors_and_warnings_and_explains_a_failed_run() {
        let run = |o: Outcome| json(&check_report(&ctx_in(".".into(), Format::Json), &o));
        // A line that isn't JSON becomes one warning.
        let e = run(outcome(Some(0), "not json", ""));
        assert_eq!(
            (
                e.status,
                e.data["errors"].clone(),
                e.data["warnings"].clone()
            ),
            (Status::Ok, json!(0), json!(1))
        );
        assert_eq!(codes(&e), ["cargo.malformed-message"]);

        let e = run(outcome(
            Some(0),
            &format!("{}\nnot json", compiler_error()),
            "",
        ));
        assert_eq!(
            (
                e.status,
                e.data["errors"].clone(),
                e.data["warnings"].clone()
            ),
            (Status::Error, json!(1), json!(1))
        );

        let e = run(outcome(Some(101), "", "line 1\nboom"));
        assert_eq!(e.status, Status::Error);
        assert_eq!(codes(&e), ["cli.command-failed"]);
        assert_eq!(e.diagnostics[0].message, "cargo check failed: line 1\nboom");

        let e = run(Outcome {
            timed_out: true,
            ..Outcome::default()
        });
        assert_eq!(codes(&e), ["cli.timeout"]);

        let ok = check_report(&text_ctx(), &outcome(Some(0), "", "")).stdout;
        assert!(ok.contains("✓ compiles  0 errors · 0 warnings"), "{ok}");
        let bad = check_report(&text_ctx(), &outcome(Some(0), &compiler_error(), "")).stdout;
        assert!(
            bad.contains("✗ doesn't compile  1 error · 0 warnings"),
            "{bad}"
        );
    }

    const LIBTEST_FAIL: &str = "test a::broken ... FAILED\n\ntest result: FAILED. 3 passed; 1 failed; 2 ignored; 0 measured; 0 filtered out\n";
    const LIBTEST_PASS: &str =
        "test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n";

    #[test]
    fn test_totals_and_the_reason_for_a_failed_run() {
        let run = |o: Outcome| json(&test_report(&ctx_in(".".into(), Format::Json), &o));
        let e = run(outcome(Some(0), LIBTEST_PASS, ""));
        assert_eq!((e.status, e.data["passed"].clone()), (Status::Ok, json!(4)));
        assert!(e.diagnostics.is_empty());

        let e = run(outcome(Some(101), LIBTEST_FAIL, ""));
        assert_eq!(e.status, Status::Error);
        assert_eq!(codes(&e), ["cli.tests-failed"]);
        assert_eq!(e.data["failures"], json!(["a::broken"]));

        let e = run(outcome(Some(0), LIBTEST_FAIL, ""));
        assert_eq!(
            e.status,
            Status::Error,
            "a failed test fails even with a clean exit"
        );

        let e = run(outcome(Some(101), "", "could not compile"));
        assert_eq!(codes(&e), ["cli.command-failed"]);
        assert_eq!(
            e.diagnostics[0].message,
            "cargo test failed: could not compile"
        );

        let e = run(Outcome {
            timed_out: true,
            ..Outcome::default()
        });
        assert_eq!(codes(&e), ["cli.timeout"]);
    }

    #[test]
    fn test_text_lists_failed_tests_or_else_the_reason() {
        let text = |o: Outcome| test_report(&text_ctx(), &o).stdout;
        let pass = text(outcome(Some(0), LIBTEST_PASS, ""));
        assert!(
            pass.contains("✓ pass  4 passed · 0 failed · 0 ignored"),
            "{pass}"
        );
        assert!(!pass.contains("Failed") && !pass.contains('✗'), "{pass}");

        let fail = text(outcome(Some(101), LIBTEST_FAIL, ""));
        assert!(
            fail.contains("Failed") && fail.contains("✗ a::broken"),
            "{fail}"
        );
        assert!(
            !fail.contains("cli.tests-failed"),
            "the names say it: {fail}"
        );
        assert!(
            fail.contains("✗ fail  3 passed · 1 failed · 2 ignored"),
            "{fail}"
        );

        let broken = text(outcome(Some(101), "", "could not compile"));
        assert!(
            broken.contains("cli.command-failed") && broken.contains("could not compile"),
            "{broken}"
        );
    }

    #[test]
    fn components_text_says_there_are_none_yet() {
        let text = components(&text_ctx()).stdout;
        assert!(text.contains("No public components yet"), "{text}");
        assert!(!text.contains("invalid"), "{text}");
    }

    #[test]
    fn diagnostics_text_has_one_section_per_namespace_and_marks_each_level() {
        let text = diagnostics(&text_ctx(), false).stdout;
        let docs = diagnostic_catalog();
        let mut namespaces: Vec<&str> = docs
            .iter()
            .map(|d| d.code.split('.').next().unwrap())
            .collect();
        namespaces.dedup();
        let lines: Vec<&str> = text.lines().collect();
        for (n, ns) in namespaces.iter().enumerate() {
            let heading = format!("  {ns}");
            let at = lines
                .iter()
                .position(|l| *l == heading)
                .unwrap_or_else(|| panic!("no {ns} section"));
            assert_eq!(lines.iter().filter(|l| **l == heading).count(), 1, "{ns}");
            assert!(
                lines[at - 1].is_empty() && !lines[at - 2].is_empty(),
                "one blank line before each section ({ns}, number {n})"
            );
        }
        for d in &docs {
            let mark = if d.level == tessryn_types::DiagnosticLevel::Error {
                "✗"
            } else {
                "!"
            };
            let line = lines.iter().find(|l| l.contains(d.code)).unwrap();
            assert!(line.contains(mark), "{line}");
        }
    }

    #[test]
    fn diagnostic_lines_show_the_source_and_the_fix() {
        let mut d = diag("cli.timeout", Severity::Error, "too slow");
        d.source = Some(tessryn_contracts::SourceSpan {
            file: "src/a.rs".into(),
            line: 3,
            column: 7,
        });
        d.hint = Some("try again".into());
        let mut p = Painter::new(ColorMode::Never);
        diagnostic_lines(&mut p, &[d]);
        let text = p.finish();
        assert!(
            text.contains("✗ cli.timeout  src/a.rs:3:7") && text.contains("too slow"),
            "{text}"
        );
        assert!(text.contains("try again"), "{text}");
    }

    /// A git repository with one committed manifest that names one test.
    fn repo(name: &str) -> PathBuf {
        let dir = scratch(name);
        git(&dir, &["init", "-q"]);
        std::fs::write(
            dir.join("manifest.json"),
            r#"{"manifest_version":"0.1","requirements":[{"id":"A-01","title":"Works","gate":"M7","checks":[{"kind":"cargo-test","package":"p","target":"t","test":"good"}]}]}"#,
        )
        .unwrap();
        git(&dir, &["add", "manifest.json"]);
        git(&dir, &["commit", "-q", "-m", "manifest"]);
        dir
    }

    struct Passes;
    impl verify::Runner for Passes {
        fn cargo_test(&self, _: &str, _: &str, test: &str, _: Duration) -> Outcome {
            outcome(
                Some(0),
                &format!(
                    "test {test} ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n"
                ),
                "",
            )
        }
    }

    #[test]
    fn only_an_unchanged_tracked_file_counts_as_committed() {
        let dir = repo("committed");
        let ctx = ctx_in(dir.clone(), Format::Json);
        assert!(committed(&ctx, "manifest.json"));
        std::fs::write(dir.join("new.json"), "{}").unwrap();
        assert!(!committed(&ctx, "new.json"), "untracked");
        std::fs::write(dir.join("manifest.json"), "{}").unwrap();
        assert!(
            !committed(&ctx, "manifest.json"),
            "changed since the commit"
        );
    }

    #[test]
    fn verify_text_marks_a_dirty_tree_and_shows_general_problems() {
        let dir = repo("verify-text");
        let ctx = ctx_in(dir.clone(), Format::Text(ColorMode::Never));
        let clean = verify(&ctx, "manifest.json", false, &Passes).stdout;
        assert!(!clean.contains("uncommitted changes"), "{clean}");
        let row = clean.lines().find(|l| l.contains("A-01")).unwrap();
        assert!(!row.contains("pass"), "a pass row shows no word: {row}");
        assert!(!clean.contains("verify.manifest-modified"), "{clean}");

        std::fs::copy(dir.join("manifest.json"), dir.join("copy.json")).unwrap();
        let dirty = verify(&ctx, "copy.json", false, &Passes).stdout;
        assert!(dirty.contains("(uncommitted changes)"), "{dirty}");
        assert!(
            dirty.contains("verify.manifest-modified"),
            "a problem with no requirement is listed: {dirty}"
        );
    }

    #[test]
    fn options_are_checked_and_skipped_with_their_values() {
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let run_it = |a: &[&str]| run(&args(a), here, &Terminal::default());
        let out = run_it(&["inspect", "--timeout-secs", "5", "--json"]);
        assert_eq!(out.code, 3, "a positive limit is fine: {}", out.stdout);
        assert_eq!(
            run_it(&["inspect", "--timeout-secs", "0", "--json"]).code,
            2
        );
        assert_eq!(run_it(&["inspect", "--color", "never", "--bogus"]).code, 2);
    }
}
