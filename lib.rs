mod browser;
#[cfg_attr(target_os = "android", path = "engine_android.rs")]
#[cfg_attr(not(target_os = "android"), path = "engine_desktop.rs")]
mod engine;
mod mask;
mod settings;

use browser::Browser;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_tabview::init())
        .setup(|app| {
            let handle = app.handle().clone();
            app.manage(Browser::new(settings::Settings::load(&handle)));
            engine::create_window(&handle)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            browser::ui_ready,
            browser::ui_layout,
            browser::tab_new,
            browser::tab_close,
            browser::tab_select,
            browser::tab_go,
            browser::tab_action,
            browser::pick_image,
            browser::window_frame,
            browser::window_action,
            browser::settings_get,
            browser::settings_save,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Browser");
}
