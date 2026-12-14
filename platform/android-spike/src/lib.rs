//! Android host for the B02 device spike.
//!
//! Android starts a NativeActivity app by calling the exported Rust function
//! `android_main` in the app's library. Everything after that is safe code in
//! `tessryn-spike`. On other targets this crate is empty.

#[cfg(target_os = "android")]
mod android {
    use tessryn_spike::app::{self, Options};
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
        let report_path = android
            .internal_data_path()
            .map(|dir| dir.join("tessryn-spike-report.json"));
        let event_loop = match EventLoop::builder().with_android_app(android).build() {
            Ok(event_loop) => event_loop,
            Err(e) => {
                eprintln!("tessryn-spike: couldn't start the event loop: {e}");
                return;
            }
        };
        let options = Options {
            report_path,
            ..Options::default()
        };
        if let Err(e) = app::run(event_loop, options) {
            eprintln!("tessryn-spike: {e}");
        }
    }
}
