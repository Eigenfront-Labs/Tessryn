//! Running a child process with a time limit and a cap on captured output.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// The most bytes kept from each of stdout and stderr.
pub const OUTPUT_CAP: usize = 4 << 20;

/// What a finished, failed-to-start or timed-out command produced.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    /// The exit code; `None` if the command didn't start, was killed or timed out.
    pub code: Option<i32>,
    /// Standard output, cut at [`OUTPUT_CAP`].
    pub stdout: String,
    /// Standard error, cut at [`OUTPUT_CAP`].
    pub stderr: String,
    /// Whether output was dropped: past the cap, or still arriving after the process
    /// ended.
    pub truncated: bool,
    /// Whether the time limit killed it.
    pub timed_out: bool,
    /// Why it didn't start, if it didn't.
    pub spawn_error: Option<String>,
}

impl Outcome {
    /// Whether it ran to completion and exited with 0.
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }
}

/// How long to keep collecting output after the process ends. A grandchild that
/// outlives it can hold the pipe open; its output after this is dropped.
const DRAIN_GRACE: Duration = Duration::from_secs(2);

#[derive(Default)]
struct Captured {
    bytes: Vec<u8>,
    truncated: bool,
    done: bool,
}

/// Reads a pipe on a thread into a shared buffer, so the caller never blocks on it.
fn drain(mut r: impl Read + Send + 'static) -> Arc<Mutex<Captured>> {
    let shared = Arc::new(Mutex::new(Captured::default()));
    let out = shared.clone();
    thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            let n = r.read(&mut buf).unwrap_or(0);
            let mut c = out.lock().unwrap_or_else(|e| e.into_inner());
            if n == 0 {
                c.done = true;
                break;
            }
            let kept = n.min(OUTPUT_CAP.saturating_sub(c.bytes.len()));
            c.bytes.extend_from_slice(&buf[..kept]);
            c.truncated |= kept < n;
        }
    });
    shared
}

fn collect(streams: &[&Arc<Mutex<Captured>>]) -> Vec<(Vec<u8>, bool)> {
    let deadline = Instant::now() + DRAIN_GRACE;
    while Instant::now() < deadline
        && !streams
            .iter()
            .all(|s| s.lock().map(|c| c.done).unwrap_or(true))
    {
        thread::sleep(Duration::from_millis(10));
    }
    streams
        .iter()
        .map(|s| {
            let c = s.lock().unwrap_or_else(|e| e.into_inner());
            (c.bytes.clone(), c.truncated || !c.done)
        })
        .collect()
}

/// Stops the command and everything it started.
fn kill_all(child: &mut Child) {
    #[cfg(unix)]
    {
        // The child leads its own process group, so this reaches its children too.
        let _ = Command::new("kill")
            .args(["-KILL", &format!("-{}", child.id())])
            .status();
    }
    let _ = child.kill();
}

/// Runs `program` with `args` in `dir`, killing it after `timeout`. Never panics on a
/// missing program: the failure is in [`Outcome::spawn_error`].
pub fn run(program: &str, args: &[&str], dir: &Path, timeout: Duration) -> Outcome {
    let mut command = Command::new(program);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let child = command
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(c) => c,
        Err(e) => {
            return Outcome {
                spawn_error: Some(format!("{program}: {e}")),
                ..Outcome::default()
            };
        }
    };
    let out = drain(child.stdout.take().expect("stdout is piped"));
    let err = drain(child.stderr.take().expect("stderr is piped"));
    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() >= deadline => {
                kill_all(&mut child);
                timed_out = true;
                break child.wait().ok();
            }
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(_) => break None,
        }
    };
    let mut both = collect(&[&out, &err]).into_iter();
    let (stdout, t1) = both.next().unwrap_or_default();
    let (stderr, t2) = both.next().unwrap_or_default();
    Outcome {
        code: if timed_out {
            None
        } else {
            status.and_then(|s| s.code())
        },
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        truncated: t1 || t2,
        timed_out,
        spawn_error: None,
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn sh(script: &str, timeout_ms: u64) -> Outcome {
        run(
            "sh",
            &["-c", script],
            Path::new("."),
            Duration::from_millis(timeout_ms),
        )
    }

    #[test]
    fn captures_output_and_exit_codes() {
        let o = sh("echo out; echo err >&2; exit 3", 10_000);
        assert_eq!(
            (o.code, o.stdout.as_str(), o.stderr.as_str()),
            (Some(3), "out\n", "err\n")
        );
        assert!(!o.success() && !o.timed_out && !o.truncated);
        assert!(sh("true", 10_000).success());
    }

    #[test]
    fn kills_a_command_that_runs_too_long() {
        let start = Instant::now();
        let o = sh("echo started; sleep 30", 300);
        assert!(o.timed_out && o.code.is_none() && !o.success());
        assert_eq!(o.stdout, "started\n");
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "took {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn a_background_child_holding_the_pipe_doesnt_hang_the_caller() {
        let start = Instant::now();
        let o = sh("(sleep 30 &) ; echo done", 10_000);
        assert!(o.success());
        assert_eq!(o.stdout, "done\n");
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "took {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn caps_large_output() {
        let o = sh("head -c 6000000 /dev/zero | tr '\\0' x", 30_000);
        assert!(o.success() && o.truncated);
        assert_eq!(o.stdout.len(), OUTPUT_CAP);
    }

    #[test]
    fn output_of_exactly_the_cap_is_complete() {
        let o = sh(
            &format!("head -c {OUTPUT_CAP} /dev/zero | tr '\\0' x"),
            30_000,
        );
        assert!(o.success() && !o.truncated);
        assert_eq!(o.stdout.len(), OUTPUT_CAP);
    }

    #[test]
    fn output_that_arrives_just_after_exit_is_still_collected() {
        let o = sh("echo a; (sleep 0.3; echo b) &", 10_000);
        assert_eq!((o.stdout.as_str(), o.truncated), ("a\nb\n", false));
    }

    #[test]
    fn reports_a_missing_program() {
        let o = run(
            "tessryn-no-such-program",
            &[],
            Path::new("."),
            Duration::from_secs(1),
        );
        assert!(o.spawn_error.is_some() && !o.success());
    }
}
