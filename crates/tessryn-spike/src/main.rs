//! The spike as an app for macOS and iOS.
//!
//! `tessryn-spike [--renderer rects|vello|vello_gpu|cpu] [--seconds N] [--report PATH]
//! [--resize-after N] [--stress] [--snapshots DIR]`. One run uses one renderer,
//! `rects` by default. `--stress` plays the hard-core stress scenes (`cpu` or
//! `vello_gpu` only); `--snapshots` writes a picture of each one there as BMP.
//!
//! On macOS the report defaults to `target/tessryn-spike/report-macos.json`. On iOS
//! the arguments come from `simctl launch`; the app runs until closed and writes its
//! report to `tessryn-spike-report.json` in its temporary folder, where
//! `platform/ios-spike/run.sh` reads it.

use std::path::PathBuf;
use std::time::Duration;

use tessryn_spike::app::{self, Options};
use tessryn_spike::features::Renderer;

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
            "--stress" => {
                options.stress = true;
                i += 1;
                continue;
            }
            "--snapshots" => {
                options.snapshots = Some(PathBuf::from(value.ok_or("--snapshots needs a folder")?));
            }
            "--seconds" => options.run_for = Some(seconds(value, "--seconds")?),
            "--resize-after" => options.resize_after = Some(seconds(value, "--resize-after")?),
            "--renderer" => {
                let name = value.ok_or("--renderer needs a name")?;
                options.renderer = Renderer::parse(name).ok_or(format!(
                    "unknown renderer {name:?}: rects, vello, vello_gpu or cpu"
                ))?;
            }
            "--report" => {
                options.report_path = Some(PathBuf::from(value.ok_or("--report needs a path")?));
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
        i += 2;
    }
    if options.stress && !matches!(options.renderer, Renderer::Cpu | Renderer::VelloGpu) {
        return Err("--stress runs with --renderer cpu or vello_gpu".into());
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
            "--renderer",
            "vello_gpu",
        ]))
        .unwrap();
        assert_eq!(o.renderer, Renderer::VelloGpu);
        assert_eq!(o.run_for, Some(Duration::from_millis(2500)));
        assert_eq!(o.resize_after, Some(Duration::from_secs(1)));
        assert_eq!(o.report_path, Some(PathBuf::from("r.json")));
        let d = options(&[]).unwrap();
        assert_eq!((d.run_for, d.resize_after), (None, None));
        assert_eq!(d.renderer, Renderer::Rects);
        assert!(d.report_path.unwrap().ends_with("report-macos.json") || cfg!(target_os = "ios"));
        assert!(!d.stress && d.snapshots.is_none());
        let s = options(&args(&[
            "--stress",
            "--renderer",
            "cpu",
            "--snapshots",
            "pics",
        ]))
        .unwrap();
        assert!(s.stress);
        assert_eq!(s.renderer, Renderer::Cpu);
        assert_eq!(s.snapshots, Some(PathBuf::from("pics")));
        assert!(
            options(&args(&["--renderer", "vello_gpu", "--stress"]))
                .unwrap()
                .stress
        );
        for bad in [
            &["--seconds"][..],
            &["--seconds", "0"],
            &["--seconds", "x"],
            &["--report"],
            &["--renderer"],
            &["--renderer", "skia"],
            &["--fast"],
            &["--stress"],
            &["--stress", "--renderer", "vello"],
            &["--snapshots"],
        ] {
            assert!(options(&args(bad)).is_err(), "{bad:?}");
        }
    }
}
