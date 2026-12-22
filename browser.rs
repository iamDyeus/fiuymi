//! Tab state and the commands behind the toolbar.
//!
//! The rule that keeps the real domain off the screen: the UI only ever receives [`TabView`]s,
//! whose address and title have already been through the masker.

use crate::{engine, mask::ImageSwap, settings::Settings};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};
use url::Url;

struct Tab {
    id: u32,
    /// `None` is the start page, which the UI draws itself.
    url: Option<Url>,
    title: String,
    icon: Option<String>,
    loading: bool,
    can_back: bool,
    can_forward: bool,
}

/// What the UI knows about a tab.
#[derive(Clone, Serialize)]
struct TabView {
    id: u32,
    address: String,
    title: String,
    icon: Option<String>,
    loading: bool,
    can_back: bool,
    can_forward: bool,
    /// One of the user's own sites, so images can be replaced.
    own: bool,
}

#[derive(Clone, Serialize)]
struct View {
    tabs: Vec<TabView>,
    active: u32,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Layout {
    /// Toolbar height in CSS pixels.
    pub top: f64,
    /// Whether the UI needs the whole window (start page, settings).
    pub covered: bool,
}

struct State {
    tabs: Vec<Tab>,
    active: u32,
    next_id: u32,
    toolbar: f64,
    overlay: bool,
    settings: Settings,
}

pub struct Browser(Mutex<State>);

/// Something that happened inside a page. Produced by the platform engines.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum PageEvent {
    Started(String),
    Finished(String),
    /// The address changed, including `history.pushState` in single-page apps.
    Url(String),
    Title(String),
    Icon(String),
    History { back: bool, forward: bool },
    /// The page wants a new tab (`target="_blank"`, `window.open`).
    Open(String),
    Notice(String),
    Shortcut(String),
    /// The result of `take()` in `swap.js`: an image and its replacement.
    Picked(Option<ImageSwap>),
}

const SWAP_SCRIPT: &str = include_str!("swap.js");
const PICK: &str = "window[Symbol.for('browser.swap')]?.pick()";

/// Proves that a `pane-key:` signal came from our own scripts. Random on every launch.
pub fn launch_key() -> &'static str {
    use std::hash::{BuildHasher, RandomState};
    static KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    KEY.get_or_init(|| format!("k{:016x}", RandomState::new().hash_one(std::process::id())))
}

impl State {
    fn tab(&mut self, id: u32) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    fn view(&self) -> View {
        let masker = self.settings.masker();
        let tabs = self
            .tabs
            .iter()
            .map(|t| {
                let address = t.url.as_ref().map(|u| masker.display(u)).unwrap_or_default();
                let title = match (&t.url, t.title.trim()) {
                    (None, _) => "New tab".into(),
                    (_, "") => address.trim_start_matches("https://").to_string(),
                    (Some(url), title) => masker.title(url, title),
                };
                let own = t.url.as_ref().and_then(|u| masker.site(u));
                // The site's tab icon is usually the logo that was just replaced.
                let icon = t.icon.clone().filter(|_| own.is_none_or(|r| r.images.is_empty()));
                TabView {
                    id: t.id,
                    address,
                    title,
                    icon,
                    own: own.is_some(),
                    loading: t.loading,
                    can_back: t.can_back,
                    can_forward: t.can_forward,
                }
            })
            .collect();
        View { tabs, active: self.active }
    }

    fn add_tab(&mut self, url: Option<Url>) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let at = self.tabs.iter().position(|t| t.id == self.active).map_or(self.tabs.len(), |i| i + 1);
        let at = if url.is_some() { at } else { self.tabs.len() };
        let loading = url.is_some();
        let tab = Tab { id, url, title: String::new(), icon: None, loading, can_back: false, can_forward: false };
        self.tabs.insert(at, tab);
        self.active = id;
        id
    }
}

impl Browser {
    pub fn new(settings: Settings) -> Self {
        let mut state = State { tabs: vec![], active: 0, next_id: 1, toolbar: 84.0, overlay: false, settings };
        state.add_tab(None);
        Browser(Mutex::new(state))
    }

    // The lock is only held inside this closure. Never call the engine from in here: page
    // callbacks run on the main thread and need the same lock.
    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Where the pages go, and which tab has a page to show.
    pub fn layout(&self) -> (Layout, Option<u32>) {
        self.with(|s| {
            let active = s.active;
            let page = s.tab(active).filter(|t| t.url.is_some()).map(|t| t.id);
            (Layout { top: s.toolbar, covered: s.overlay || page.is_none() }, page)
        })
    }

    /// `swap.js` with the current replacements filled in.
    pub fn swap_script(&self) -> String {
        let sites = self.with(|s| {
            let rules = if s.settings.masking { &s.settings.rules[..] } else { &[] };
            serde_json::Value::Array(rules.iter().filter_map(|r| r.swap_config()).collect())
        });
        SWAP_SCRIPT.replace("__KEY__", launch_key()).replace("__SITES__", &sites.to_string())
    }

    #[cfg_attr(target_os = "android", allow(dead_code))]
    pub fn is_own(&self, url: &Url) -> bool {
        self.with(|s| s.settings.masker().site(url).is_some())
    }

    #[cfg_attr(target_os = "android", allow(dead_code))]
    pub fn open_pages(&self) -> Vec<u32> {
        self.with(|s| s.tabs.iter().filter(|t| t.url.is_some()).map(|t| t.id).collect())
    }
}

/// Sends the current tabs to the UI and puts the right page on screen.
fn refresh(app: &AppHandle) {
    push_view(app);
    engine::arrange(app);
    engine::focus(app);
}

fn push_view(app: &AppHandle) {
    let view = app.state::<Browser>().with(|s| s.view());
    let _ = app.emit_to("chrome", "view", view);
}

/// Entry point for everything the engines report.
pub fn on_page_event(app: &AppHandle, id: u32, event: PageEvent) {
    let browser = app.state::<Browser>();
    let changed = browser.with(|s| {
        // Titles and icons of the previous page must not linger on the next one.
        let Some(tab) = s.tab(id) else { return false };
        match &event {
            PageEvent::Started(url) => {
                let next = Url::parse(url).ok().filter(is_web);
                if next.is_none() {
                    return false;
                }
                let same_site = tab.url.as_ref().map(Url::origin) == next.as_ref().map(Url::origin);
                if !same_site {
                    tab.icon = None;
                    tab.title.clear();
                }
                tab.url = next;
                tab.loading = true;
                true
            }
            PageEvent::Finished(url) => {
                if let Some(url) = Url::parse(url).ok().filter(is_web) {
                    tab.url = Some(url);
                }
                tab.loading = false;
                true
            }
            PageEvent::Url(url) => match Url::parse(url).ok().filter(is_web) {
                Some(url) if tab.url.as_ref() != Some(&url) => {
                    tab.url = Some(url);
                    true
                }
                _ => false,
            },
            PageEvent::Title(title) => {
                tab.title = title.clone();
                true
            }
            PageEvent::Icon(icon) => {
                tab.icon = Some(icon.clone()).filter(|i| i.starts_with("http") || i.starts_with("data:image/"));
                true
            }
            PageEvent::History { back, forward } => {
                (tab.can_back, tab.can_forward) = (*back, *forward);
                true
            }
            _ => false,
        }
    });
    if changed {
        push_view(app);
    }

    match event {
        PageEvent::Open(url) => {
            if let Some(url) = Url::parse(&url).ok().filter(is_web) {
                // Creating a webview from inside a webview callback deadlocks on Windows.
                let app = app.clone();
                std::thread::spawn(move || {
                    let _ = open_tab(&app, Some(url));
                });
            }
        }
        PageEvent::Notice(text) => {
            let text = browser.with(|s| s.settings.masker().text(&text));
            let _ = app.emit_to("chrome", "notice", text);
        }
        PageEvent::Shortcut(key) => {
            match key.as_str() {
                "l" => engine::focus_ui(app),
                "picked" => engine::take_picked(app, id),
                _ => {}
            }
            let _ = app.emit_to("chrome", "shortcut", key);
        }
        PageEvent::Picked(Some(image)) if image.is_valid() => {
            let app = app.clone();
            std::thread::spawn(move || remember_image(&app, id, image));
        }
        _ => {}
    }
}

fn remember_image(app: &AppHandle, id: u32, image: ImageSwap) {
    let saved = app.state::<Browser>().with(|s| {
        let url = s.tab(id)?.url.clone()?;
        let real = s.settings.masker().site(&url)?.real.clone();
        let rule = s.settings.rules.iter_mut().find(|r| r.real == real)?;
        rule.images.retain(|i| i.key != image.key);
        rule.images.push(image);
        Some(s.settings.clone())
    });
    let Some(settings) = saved else { return };
    let text = match settings.save(app) {
        Ok(()) => "Image replaced".to_string(),
        Err(e) => e,
    };
    engine::set_swaps(app);
    engine::eval(app, id, app.state::<Browser>().swap_script());
    push_view(app);
    let _ = app.emit_to("chrome", "settings", settings);
    let _ = app.emit_to("chrome", "notice", text);
}

fn is_web(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
}

fn open_tab(app: &AppHandle, url: Option<Url>) -> Result<(), String> {
    let id = app.state::<Browser>().with(|s| s.add_tab(url.clone()));
    push_view(app);
    if let Some(url) = url {
        engine::create(app, id, url)?;
    }
    engine::arrange(app);
    engine::focus(app);
    Ok(())
}

// Commands. They are all async so they run off the main thread, which the engines rely on.
// Capabilities already keep web pages away from these.

#[tauri::command]
pub async fn ui_ready(app: AppHandle) -> Result<(), String> {
    engine::start(&app)?;
    refresh(&app);
    Ok(())
}

#[tauri::command]
pub async fn ui_layout(app: AppHandle, top: f64, overlay: bool) {
    let changed = app.state::<Browser>().with(|s| {
        let changed = s.toolbar != top || s.overlay != overlay;
        (s.toolbar, s.overlay) = (top.clamp(0.0, 400.0), overlay);
        changed
    });
    if changed {
        engine::arrange(&app);
    }
}

#[tauri::command]
pub async fn tab_new(app: AppHandle) -> Result<(), String> {
    open_tab(&app, None)
}

#[tauri::command]
pub async fn tab_close(app: AppHandle, id: u32) -> Result<(), String> {
    let had_page = app.state::<Browser>().with(|s| {
        let index = s.tabs.iter().position(|t| t.id == id)?;
        let tab = s.tabs.remove(index);
        if s.tabs.is_empty() {
            s.add_tab(None);
        } else if s.active == id {
            s.active = s.tabs[index.min(s.tabs.len() - 1)].id;
        }
        Some(tab.url.is_some())
    });
    if had_page == Some(true) {
        engine::close(&app, id)?;
    }
    refresh(&app);
    Ok(())
}

#[tauri::command]
pub async fn tab_select(app: AppHandle, id: u32) {
    app.state::<Browser>().with(|s| {
        if s.tab(id).is_some() {
            s.active = id;
        }
    });
    refresh(&app);
}

/// Opens whatever was typed in the address bar.
#[tauri::command]
pub async fn tab_go(app: AppHandle, input: String) -> Result<(), String> {
    let target = app.state::<Browser>().with(|s| {
        let active = s.active;
        let current = s.tab(active)?.url.clone();
        let masker = s.settings.masker();
        // Enter on an untouched address reloads exactly what is open.
        let url = match current.as_ref().filter(|u| masker.display(u) == input.trim()) {
            Some(url) => url.clone(),
            None => masker.parse_input(&input, &s.settings.search)?,
        };
        let tab = s.tab(active)?;
        tab.url = Some(url.clone());
        tab.loading = true;
        tab.title.clear();
        tab.icon = None;
        Some((active, url, current.is_some()))
    });
    let Some((id, url, has_page)) = target else { return Ok(()) };
    push_view(&app);
    if has_page {
        engine::navigate(&app, id, url)?;
    } else {
        engine::create(&app, id, url)?;
    }
    engine::arrange(&app);
    engine::focus(&app);
    Ok(())
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Back,
    Forward,
    Reload,
    Stop,
}

#[tauri::command]
pub async fn tab_action(app: AppHandle, action: Action) -> Result<(), String> {
    match app.state::<Browser>().layout().1 {
        Some(id) => {
            if matches!(action, Action::Stop) {
                app.state::<Browser>().with(|s| s.tab(id).map(|t| t.loading = false));
                push_view(&app);
            }
            engine::act(&app, id, action)
        }
        None => Ok(()),
    }
}

/// Starts choosing an image to replace on the page that is open (F12).
#[tauri::command]
pub async fn pick_image(app: AppHandle) {
    if let Some(id) = app.state::<Browser>().layout().1 {
        engine::eval(&app, id, PICK.into());
        engine::focus(&app);
    }
}

/// Whether the UI draws the window buttons, and which maximise icon to show.
#[derive(Clone, Serialize)]
pub struct Frame {
    pub custom: bool,
    pub maximized: bool,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowAction {
    Minimize,
    Maximize,
    Close,
}

#[tauri::command]
pub async fn window_frame(app: AppHandle) -> Frame {
    engine::frame(&app)
}

#[tauri::command]
pub async fn window_action(app: AppHandle, action: WindowAction) -> Result<(), String> {
    engine::window_action(&app, action)
}

#[tauri::command]
pub async fn settings_get(app: AppHandle) -> Settings {
    app.state::<Browser>().with(|s| s.settings.clone())
}

#[tauri::command]
pub async fn settings_save(app: AppHandle, settings: Settings) -> Result<Settings, String> {
    let settings = settings.checked()?;
    settings.save(&app)?;
    // Pages keep their originals only until they are edited, so changed sites load afresh.
    let stale = app.state::<Browser>().with(|s| {
        let old = std::mem::replace(&mut s.settings, settings.clone());
        let (before, after) = (old.masker(), settings.masker());
        let swaps = |rule: Option<&crate::mask::Rule>| rule.map(|r| (r.texts.clone(), r.images.clone())).unwrap_or_default();
        s.tabs
            .iter()
            .filter(|t| t.url.as_ref().is_some_and(|u| swaps(before.site(u)) != swaps(after.site(u))))
            .filter_map(|t| Some((t.id, t.url.clone()?)))
            .collect::<Vec<_>>()
    });
    engine::set_swaps(&app);
    for (id, url) in stale {
        engine::reopen(&app, id, url)?;
    }
    push_view(&app);
    engine::arrange(&app);
    Ok(settings)
}
