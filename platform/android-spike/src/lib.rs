//! Android host for the B02 device spike.
//!
//! Android starts a NativeActivity app by calling the exported Rust function
//! `android_main` in the app's library. Everything after that is safe code in
//! `tessryn-spike`. On other targets this crate is empty.
//!
//! Android apps get no command line, so `platform/android-spike/run.sh` picks the
//! renderer by writing its name to `renderer` in the app's files folder.

#[cfg(target_os = "android")]
mod android {
    use tessryn_spike::app::{self, Options};
    use tessryn_spike::features::Renderer;
    use winit::event_loop::EventLoop;
    use winit::platform::android::EventLoopBuilderExtAndroid;
    use winit::platform::android::activity::AndroidApp;

    /// Android's entry point, called once on the app's main thread.
    ///
    /// The one `unsafe` item in the workspace (ADR-0009): exporting the symbol
    /// `android_main` unmangled, so Android can find it, is an unsafe attribute in
    /// Rust 2024. The function itself does nothing unsafe.
    #[allow(unsafe_code)]
    #[unsafe(no_mangle)]
    fn android_main(android: AndroidApp) {
        let dir = android.internal_data_path();
        let report_path = dir.as_ref().map(|d| d.join("tessryn-spike-report.json"));
        let renderer = dir
            .as_ref()
            .and_then(|d| std::fs::read_to_string(d.join("renderer")).ok())
            .and_then(|name| Renderer::parse(&name))
            .unwrap_or_default();
        // `stress` in `suite` plays the hard-core stress scenes (ADR-0005).
        let stress = dir
            .as_ref()
            .and_then(|d| std::fs::read_to_string(d.join("suite")).ok())
            .is_some_and(|s| s.trim() == "stress");
        let event_loop = match EventLoop::builder().with_android_app(android).build() {
            Ok(event_loop) => event_loop,
            Err(e) => {
                eprintln!("tessryn-spike: couldn't start the event loop: {e}");
                return;
            }
        };
        let options = Options {
            report_path,
            renderer,
            stress,
            ..Options::default()
        };
        if let Err(e) = app::run(event_loop, options) {
            eprintln!("tessryn-spike: {e}");
        }
    }
}
