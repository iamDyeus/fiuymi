//! Native browser tabs for Android.
//!
//! Tauri's `Window::add_child` is desktop-only, so on Android the tabs are plain
//! `android.webkit.WebView`s that the Kotlin half of this plugin stacks on top of the UI.
//! On other platforms this plugin does nothing.

use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

#[cfg(target_os = "android")]
mod android {
    use serde_json::Value;
    use tauri::{plugin::PluginHandle, Runtime};

    pub struct TabView<R: Runtime>(pub(crate) PluginHandle<R>);

    impl<R: Runtime> TabView<R> {
        /// Runs a command of `TabViewPlugin.kt`. Blocks, so never call it on the main thread.
        pub fn run(&self, command: &str, args: Value) -> Result<(), String> {
            self.0
                .run_mobile_plugin::<Value>(command, args)
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
    }
}
#[cfg(target_os = "android")]
pub use android::TabView;

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("tabview")
        .setup(|_app, _api| {
            #[cfg(target_os = "android")]
            {
                use tauri::Manager;
                let handle = _api.register_android_plugin("app.pane.tabview", "TabViewPlugin")?;
                _app.manage(TabView(handle));
            }
            Ok(())
        })
        .build()
}
