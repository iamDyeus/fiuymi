//! Desktop tabs: each one is a child webview below the toolbar.
//! WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux.

use crate::browser::{launch_key, on_page_event, Action, Browser, Frame, PageEvent, WindowAction};
use std::{collections::HashMap, sync::Mutex, time::Duration};
use tauri::{
    webview::{DownloadEvent, NewWindowResponse, PageLoadEvent, WebviewBuilder},
    window::WindowBuilder,
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Webview, WebviewUrl, WindowEvent,
};
use url::Url;

/// Runs in every page: forwards browser shortcuts, which the page would otherwise swallow, by
/// "navigating" to a scheme that `on_navigation` catches. `__KEY__` is random per launch so
/// pages can't press the buttons themselves.
const PAGE_SCRIPT: &str = r#"(() => {
  if (window.top !== window) return;
  // The engines' own error pages print the real host name: WebView2 on a chrome-error: page,
  // WebKitGTK as one bare line of text.
  const cover = () => {
    const body = document.body;
    const bare = body && !body.children.length && body.textContent.length < 300 && body.textContent.includes(location.hostname);
    if (location.protocol !== 'chrome-error:' && !bare) return;
    document.title = 'Page not available';
    body.innerHTML = '<div style="font:16px system-ui;max-width:32rem;margin:18vh auto;padding:0 24px"><h1 style="font-size:24px">This page can\u2019t be reached</h1><p>Check your connection, then reload.</p></div>';
  };
  document.readyState === 'loading' ? addEventListener('DOMContentLoaded', cover) : cover();
  const mac = navigator.platform.startsWith('Mac');
  addEventListener('keydown', (e) => {
    if (!e.isTrusted) return;
    const mod = mac ? e.metaKey : e.ctrlKey;
    const key = e.key.toLowerCase();
    let name = null;
    if (mod && !e.altKey && !e.shiftKey && ['t', 'w', 'l', 'r'].includes(key)) name = key;
    else if (e.key === 'F5') name = 'r';
    else if (e.key === 'F12') name = 'pick';
    else if (e.ctrlKey && e.key === 'Tab') name = e.shiftKey ? 'prev' : 'next';
    else if (e.altKey && !mac && e.key === 'ArrowLeft') name = 'back';
    else if (e.altKey && !mac && e.key === 'ArrowRight') name = 'forward';
    if (!name) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    location.href = 'pane-key://__KEY__/' + name;
  }, true);
})();"#;

const ICON_SCRIPT: &str = r#"(() => {
  const link = [...document.querySelectorAll('link[rel~="icon"]')].pop();
  return link ? link.href : location.origin + '/favicon.ico';
})()"#;

fn report_history(app: &AppHandle, page: &Webview, id: u32) {
    // Pages can't tell which direction has entries (`navigation.canGoBack` ignores other
    // subdomains), so both buttons light up once there is somewhere to go.
    let app = app.clone();
    let _ = page.eval_with_callback("history.length > 1", move |json| {
        let any = json == "true";
        on_page_event(&app, id, PageEvent::History { back: any, forward: any });
    });
}

fn label(id: u32) -> String {
    format!("tab-{id}")
}

fn page(app: &AppHandle, id: u32) -> Result<Webview, String> {
    app.get_webview(&label(id)).ok_or_else(|| "That tab is gone".into())
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub fn create_window(app: &AppHandle) -> tauri::Result<()> {
    let size = LogicalSize::new(1280.0, 820.0);
    let window = WindowBuilder::new(app, "main")
        .title("Browser")
        .inner_size(size.width, size.height)
        .min_inner_size(480.0, 360.0)
        .visible(false)
        .build()?;
    window.add_child(
        WebviewBuilder::new("chrome", WebviewUrl::App("index.html".into())),
        LogicalPosition::new(0.0, 0.0),
        size,
    )?;
    if custom_frame() {
        // Done after the window exists: that is when Tauri adds the resize strip along the top.
        window.set_decorations(false)?;
        window.set_shadow(true)?;
    }
    window.show()?;
    let app = app.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }) {
            arrange(&app);
            let _ = app.emit_to("chrome", "frame", frame(&app));
        }
    });
    Ok(())
}

/// On Windows the tabs sit in the title bar. macOS and Linux keep their native one.
/// `PANE_CUSTOM_FRAME=1` turns it on elsewhere in debug builds, to work on it.
fn custom_frame() -> bool {
    cfg!(windows) || (cfg!(debug_assertions) && std::env::var_os("PANE_CUSTOM_FRAME").is_some())
}

pub fn frame(app: &AppHandle) -> Frame {
    let maximized = app.get_window("main").is_some_and(|w| w.is_maximized().unwrap_or(false));
    Frame { custom: custom_frame(), maximized }
}

pub fn window_action(app: &AppHandle, action: WindowAction) -> Result<(), String> {
    let window = app.get_window("main").ok_or("The window is gone")?;
    match action {
        WindowAction::Minimize => window.minimize(),
        WindowAction::Maximize if window.is_maximized().unwrap_or(false) => window.unmaximize(),
        WindowAction::Maximize => window.maximize(),
        WindowAction::Close => window.close(),
    }
    .map_err(text)
}

/// Watches the addresses. Single-page apps change them without loading anything, so there is no
/// event to listen for on desktop.
pub fn start(app: &AppHandle) -> Result<(), String> {
    static STARTED: std::sync::Once = std::sync::Once::new();
    let app = app.clone();
    STARTED.call_once(move || {
        std::thread::spawn(move || {
            let mut last: HashMap<u32, Url> = HashMap::new();
            loop {
                std::thread::sleep(Duration::from_millis(250));
                let open = app.state::<Browser>().open_pages();
                last.retain(|id, _| open.contains(id));
                for id in open {
                    let Some(page) = app.get_webview(&label(id)) else { continue };
                    let Ok(url) = page.url() else { continue };
                    // Only report real changes, or a slow load would flicker back to the old page.
                    if last.insert(id, url.clone()).is_some_and(|old| old != url) {
                        on_page_event(&app, id, PageEvent::Url(url.into()));
                        report_history(&app, &page, id);
                    }
                }
            }
        });
    });
    Ok(())
}

/// Sizes the UI and shows the active page. Hidden pages keep running.
pub fn arrange(app: &AppHandle) {
    let Some(window) = app.get_window("main") else { return };
    let (Ok(size), Ok(scale)) = (window.inner_size(), window.scale_factor()) else { return };
    let size = size.to_logical::<f64>(scale);
    if size.width < 1.0 || size.height < 1.0 {
        return; // minimised
    }
    let (layout, active) = app.state::<Browser>().layout();
    let shown = active.filter(|_| !layout.covered).map(label);

    for webview in window.webviews() {
        if webview.label() == "chrome" {
            let height = if shown.is_some() { layout.top } else { size.height };
            let _ = webview.set_size(LogicalSize::new(size.width, height));
        } else if Some(webview.label()) == shown.as_deref() {
            let _ = webview.set_position(LogicalPosition::new(0.0, layout.top));
            let _ = webview.set_size(LogicalSize::new(size.width, (size.height - layout.top).max(1.0)));
            let _ = webview.show();
        } else {
            let _ = webview.hide();
        }
    }
}

pub fn eval(app: &AppHandle, id: u32, script: String) {
    if let Ok(page) = page(app, id) {
        let _ = page.eval(script);
    }
}

/// Pages ask for the current replacements as they load (see `create`), so nothing to do here.
pub fn set_swaps(_app: &AppHandle) {}

/// Loads a page afresh. A new webview, because the old one keeps the replacements it was made with.
pub fn reopen(app: &AppHandle, id: u32, url: Url) -> Result<(), String> {
    close(app, id)?;
    for _ in 0..50 {
        if app.get_webview(&label(id)).is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    create(app, id, url)
}

pub fn take_picked(app: &AppHandle, id: u32) {
    let Ok(page) = page(app, id) else { return };
    let app = app.clone();
    let _ = page.eval_with_callback("window[Symbol.for('browser.swap')]?.take() ?? null", move |json| {
        if let Ok(picked) = serde_json::from_str(&json) {
            on_page_event(&app, id, PageEvent::Picked(picked));
        }
    });
}

pub fn create(app: &AppHandle, id: u32, url: Url) -> Result<(), String> {
    let window = app.get_window("main").ok_or("The window is gone")?;
    let (nav, load, title, open, down) = (app.clone(), app.clone(), app.clone(), app.clone(), app.clone());
    static NAMES: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

    let builder = WebviewBuilder::new(label(id), WebviewUrl::External(url))
        .initialization_script(PAGE_SCRIPT.replace("__KEY__", launch_key()))
        .initialization_script(app.state::<Browser>().swap_script())
        .zoom_hotkeys_enabled(true)
        .disable_drag_drop_handler() // lets pages use HTML5 drag and drop
        .on_navigation(move |url| {
            if url.scheme() != "pane-key" {
                return true;
            }
            if url.host_str() == Some(launch_key()) {
                let key = url.path().trim_matches('/').to_string();
                on_page_event(&nav, id, PageEvent::Shortcut(key));
            }
            false
        })
        .on_page_load(move |webview, payload| {
            let url = payload.url().to_string();
            match payload.event() {
                PageLoadEvent::Started => {
                    // The script above is from when the tab opened; this has the latest settings.
                    let browser = load.state::<Browser>();
                    if browser.is_own(payload.url()) {
                        let _ = webview.eval(browser.swap_script());
                    }
                    on_page_event(&load, id, PageEvent::Started(url));
                }
                PageLoadEvent::Finished => {
                    on_page_event(&load, id, PageEvent::Finished(url));
                    report_history(&load, &webview, id);
                    let app = load.clone();
                    let _ = webview.eval_with_callback(ICON_SCRIPT, move |json| {
                        if let Ok(icon) = serde_json::from_str::<String>(&json) {
                            on_page_event(&app, id, PageEvent::Icon(icon));
                        }
                    });
                }
            }
        })
        .on_document_title_changed(move |_, t| on_page_event(&title, id, PageEvent::Title(t)))
        // System popup windows print the real address in their title bar, so popups become tabs.
        .on_new_window(move |url, _| {
            on_page_event(&open, id, PageEvent::Open(url.into()));
            NewWindowResponse::Deny
        })
        .on_download(move |_, event| {
            match event {
                DownloadEvent::Requested { url, destination } => {
                    let name = destination
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .or_else(|| url.path_segments()?.next_back().filter(|s| !s.is_empty()).map(Into::into))
                        .unwrap_or_else(|| "download".into());
                    if let Ok(dir) = down.path().download_dir() {
                        *destination = free_path(&dir, &name);
                    }
                    let saved = destination.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(name);
                    NAMES.lock().unwrap().get_or_insert_default().insert(url.to_string(), saved.clone());
                    on_page_event(&down, id, PageEvent::Notice(format!("Downloading {saved}")));
                }
                // macOS does not report the path here, so use the name remembered above.
                DownloadEvent::Finished { url, success, .. } => {
                    let name = NAMES.lock().unwrap().get_or_insert_default().remove(url.as_str());
                    let name = name.unwrap_or_else(|| "file".into());
                    let text = if success { format!("Saved {name} to Downloads") } else { format!("{name} did not download") };
                    on_page_event(&down, id, PageEvent::Notice(text));
                }
                _ => {}
            }
            true
        });
    // Without this, many sites serve WKWebView a cut-down page.
    #[cfg(target_os = "macos")]
    let builder = builder.user_agent(
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Safari/605.1.15",
    );

    let (layout, _) = app.state::<Browser>().layout();
    let scale = window.scale_factor().map_err(text)?;
    let size = window.inner_size().map_err(text)?.to_logical::<f64>(scale);
    window
        .add_child(
            builder,
            LogicalPosition::new(0.0, layout.top),
            LogicalSize::new(size.width, (size.height - layout.top).max(1.0)),
        )
        .map_err(text)?;
    Ok(())
}

/// `report.pdf` -> `report (1).pdf` when the first one is taken.
fn free_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, format!(".{ext}")),
        _ => (name, String::new()),
    };
    let numbered = (1..).map(|n| dir.join(format!("{stem} ({n}){ext}")));
    std::iter::once(dir.join(name)).chain(numbered).find(|p| !p.exists()).unwrap()
}

pub fn navigate(app: &AppHandle, id: u32, url: Url) -> Result<(), String> {
    page(app, id)?.navigate(url).map_err(text)
}

pub fn close(app: &AppHandle, id: u32) -> Result<(), String> {
    page(app, id)?.close().map_err(text)
}

pub fn act(app: &AppHandle, id: u32, action: Action) -> Result<(), String> {
    let page = page(app, id)?;
    match action {
        Action::Back => page.eval("history.back()"),
        Action::Forward => page.eval("history.forward()"),
        Action::Reload => page.reload(),
        Action::Stop => page.eval("window.stop()"),
    }
    .map_err(text)
}

/// Gives the keyboard to the page on screen, or to the address bar if there is none.
pub fn focus(app: &AppHandle) {
    let (layout, active) = app.state::<Browser>().layout();
    let target = active.filter(|_| !layout.covered).map_or("chrome".into(), label);
    if let Some(webview) = app.get_webview(&target) {
        let _ = webview.set_focus();
    }
}

pub fn focus_ui(app: &AppHandle) {
    if let Some(chrome) = app.get_webview("chrome") {
        let _ = chrome.set_focus();
    }
}
