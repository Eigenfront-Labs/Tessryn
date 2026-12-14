//! The spike as an app for macOS and iOS.
//!
//! On macOS: `tessryn-spike [--seconds N] [--report PATH] [--resize-after N]`. The
//! report defaults to `target/tessryn-spike/report-macos.json`.
//!
//! On iOS the app takes no arguments: it runs until closed and writes its report to
//! `tessryn-spike-report.json` in its temporary folder, where
//! `platform/ios-spike/run.sh` reads it.

use std::path::PathBuf;
use std::time::Duration;

use tessryn_spike::app::{self, Options};

fn options(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        report_path: Some(if cfg!(target_os = "ios") {
            std::env::temp_dir().join("tessryn-spike-report.json")
        } else {
            PathBuf::from("target/tessryn-spike/report-macos.json")
        }),
        ..Options::default()
    };
    let seconds = |v: Option<&String>, name: &str| {
        v.and_then(|s| s.parse::<f64>().ok())
            .filter(|s| s.is_finite() && *s > 0.0)
            .map(Duration::from_secs_f64)
            .ok_or(format!("{name} needs a positive number of seconds"))
    };
    let mut i = 0;
    while i < args.len() {
        let value = args.get(i + 1);
        match args[i].as_str() {
            "--seconds" => options.run_for = Some(seconds(value, "--seconds")?),
            "--resize-after" => options.resize_after = Some(seconds(value, "--resize-after")?),
            "--report" => {
                options.report_path = Some(PathBuf::from(value.ok_or("--report needs a path")?));
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
        i += 2;
    }
    Ok(options)
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = options(&args).and_then(|options| {
        let event_loop = winit::event_loop::EventLoop::new()
            .map_err(|e| format!("couldn't start the event loop: {e}"))?;
        app::run(event_loop, options)
    });
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("tessryn-spike: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn options_parse_and_bad_ones_are_refused() {
        let o = options(&args(&[
            "--seconds",
            "2.5",
            "--resize-after",
            "1",
            "--report",
            "r.json",
        ]))
        .unwrap();
        assert_eq!(o.run_for, Some(Duration::from_millis(2500)));
        assert_eq!(o.resize_after, Some(Duration::from_secs(1)));
        assert_eq!(o.report_path, Some(PathBuf::from("r.json")));
        let d = options(&[]).unwrap();
        assert_eq!((d.run_for, d.resize_after), (None, None));
        assert!(d.report_path.unwrap().ends_with("report-macos.json") || cfg!(target_os = "ios"));
        for bad in [
            &["--seconds"][..],
            &["--seconds", "0"],
            &["--seconds", "x"],
            &["--report"],
            &["--fast"],
        ] {
            assert!(options(&args(bad)).is_err(), "{bad:?}");
        }
    }
}
