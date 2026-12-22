//! Android tabs: hands everything to `TabViewPlugin.kt`.

use crate::browser::{launch_key, on_page_event, Action, Browser, Frame, PageEvent, WindowAction};
use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{
    ipc::{Channel, InvokeResponseBody},
    AppHandle, Manager, WebviewUrl, WebviewWindowBuilder,
};
use tauri_plugin_tabview::TabView;
use url::Url;

#[derive(Deserialize)]
struct Message {
    id: u32,
    #[serde(flatten)]
    event: PageEvent,
}

fn run(app: &AppHandle, command: &str, args: Value) -> Result<(), String> {
    app.state::<TabView<tauri::Wry>>().run(command, args)
}

pub fn create_window(app: &AppHandle) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, "chrome", WebviewUrl::App("index.html".into())).build()?;
    Ok(())
}

pub fn start(app: &AppHandle) -> Result<(), String> {
    let handle = app.clone();
    let events: Channel<Value> = Channel::new(move |body| {
        if let InvokeResponseBody::Json(json) = body {
            if let Ok(message) = serde_json::from_str::<Message>(&json) {
                on_page_event(&handle, message.id, message.event);
            }
        }
        Ok(())
    });
    run(app, "start", json!({ "events": events, "key": launch_key(), "script": app.state::<Browser>().swap_script() }))
}

/// Android runs this in every page before the page's own scripts.
pub fn set_swaps(app: &AppHandle) {
    let _ = run(app, "swaps", json!({ "script": app.state::<Browser>().swap_script() }));
}

pub fn eval(app: &AppHandle, id: u32, script: String) {
    let _ = run(app, "eval", json!({ "id": id, "script": script }));
}

/// `set_swaps` already gave the tab its new script.
pub fn reopen(app: &AppHandle, id: u32, _url: Url) -> Result<(), String> {
    act(app, id, Action::Reload)
}

/// Kotlin sends the picked image along by itself.
pub fn take_picked(_app: &AppHandle, _id: u32) {}

pub fn arrange(app: &AppHandle) {
    let (layout, active) = app.state::<Browser>().layout();
    let id = active.filter(|_| !layout.covered).unwrap_or(0); // 0 = no page on screen
    let _ = run(app, "arrange", json!({ "id": id, "top": layout.top }));
}

pub fn create(app: &AppHandle, id: u32, url: Url) -> Result<(), String> {
    run(app, "create", json!({ "id": id, "url": url }))
}

pub fn navigate(app: &AppHandle, id: u32, url: Url) -> Result<(), String> {
    run(app, "navigate", json!({ "id": id, "url": url }))
}

pub fn close(app: &AppHandle, id: u32) -> Result<(), String> {
    run(app, "close", json!({ "id": id }))
}

pub fn act(app: &AppHandle, id: u32, action: Action) -> Result<(), String> {
    let name = match action {
        Action::Back => "back",
        Action::Forward => "forward",
        Action::Reload => "reload",
        Action::Stop => "stop",
    };
    run(app, "act", json!({ "id": id, "action": name }))
}

/// Android moves focus by touch.
pub fn focus(_app: &AppHandle) {}

pub fn focus_ui(_app: &AppHandle) {}

pub fn frame(_app: &AppHandle) -> Frame {
    Frame { custom: false, maximized: false }
}

pub fn window_action(_app: &AppHandle, _action: WindowAction) -> Result<(), String> {
    Ok(())
}
