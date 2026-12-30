//! The icon in the menu bar: what waits and what runs, a new task from any app, and Tota going on while its window is
//! closed. On Windows and Linux it sits in the system tray.

use crate::engine::Engine;
use crate::store::{Run, Status};
use serde_json::json;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;

/// Opens the box for a new task from any app. Ctrl+Alt+T is the terminal on many a Linux.
const KEYS: &str = if cfg!(target_os = "linux") { "Ctrl+Alt+N" } else { "Ctrl+Alt+T" };
/// More would make the menu too long. The window has them all.
const ROWS: usize = 6;
/// Letters of a title.
const MOST: usize = 44;
const EVERY: Duration = Duration::from_millis(500);

#[derive(Default)]
pub struct Bar {
    icon: Mutex<Option<TrayIcon>>,
    /// Something changed since the menu was made.
    stale: AtomicBool,
    keys: Mutex<Keys>,
    /// The window leaves full screen, and is hidden after that.
    hiding: AtomicBool,
    /// The question before quitting is open.
    leaving: AtomicBool,
    /// What the window should show next. It fetches this, because a message is lost on a window that still loads.
    wanted: Mutex<Option<Wanted>>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Wanted {
    Run(String),
    New,
}

/// Whether the shortcut works, and if it doesn't, why.
#[derive(Default, Clone, Copy, PartialEq)]
enum Keys {
    #[default]
    Off,
    On,
    Taken,
}

#[derive(Debug, Clone, PartialEq)]
struct Row {
    id: String,
    text: String,
}

/// All there is to see in the menu bar.
#[derive(Debug, Clone, PartialEq)]
struct Look {
    needs: Vec<Row>,
    works: Vec<Row>,
    /// How many there are, also those that are not listed.
    waiting: usize,
    working: usize,
    queued: usize,
    paused: bool,
    shown: bool,
}

/// What a task wants from the user, in the words the window uses. See `needsYou` and `statusText` in format.ts, and
/// tests/needs.json, which both are held to.
pub fn needs(r: &Run) -> Option<&'static str> {
    if r.archived {
        return None;
    }
    let ready = r.proposals.iter().find(|p| p.state == "ready").map(|p| match p.kind.as_str() {
        "slack_reply" => "Reply ready",
        "linear_comment" | "jira_comment" | "sentry_comment" => "Comment ready",
        "pr_review" => "Review ready",
        _ => "Issue ready",
    });
    match r.status {
        Status::Waiting => Some(match r.gates.first().map_or("", |g| g.kind.as_str()) {
            "plan" => "Plan to approve",
            "question" => "Has a question",
            "day" => "Wants to start work",
            "command" => "Wants to run a command",
            "path" => "Wants to edit a sensitive file",
            "steps" => "Reached its step limit",
            "tool" => "Wants to use a tool",
            "pr" => "Pull request to approve",
            "thread" => "Wants to use another thread",
            _ => "Needs an answer",
        }),
        Status::Review => Some("Ready to review"),
        Status::Error if !r.seen => Some("Failed"),
        Status::Queued | Status::Running => None,
        _ => ready,
    }
}

/// A title on one row of the menu.
fn label(title: &str) -> String {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let cut = if title.chars().count() > MOST { format!("{}…", title.chars().take(MOST - 1).collect::<String>().trim_end()) } else { title };
    // A single & would underline the letter after it.
    cut.replace('&', "&&")
}

fn look(e: &Engine) -> Look {
    let runs = e.list_runs();
    let row = |r: &Run, about: &str| {
        Row { id: r.id.clone(), text: format!("{}  ·  {about}", label(&r.title)) }
    };
    let project = |r: &Run| label(&crate::git::base_name(Path::new(&r.workspace)));
    let waiting: Vec<Row> = runs.iter().filter_map(|r| needs(r).map(|why| row(r, why))).collect();
    let working: Vec<Row> = runs.iter().filter(|r| matches!(r.status, Status::Queued | Status::Running) && !r.lined()).map(|r| row(r, &project(r))).collect();
    Look {
        waiting: waiting.len(),
        working: working.len(),
        queued: runs.iter().filter(|r| r.lined()).count(),
        needs: waiting.into_iter().take(ROWS).collect(),
        works: working.into_iter().take(ROWS).collect(),
        paused: e.paused(),
        shown: e.config().menu_bar,
    }
}

fn summary(l: &Look) -> String {
    let tasks = |n: usize| if n == 1 { "1 task".to_string() } else { format!("{n} tasks") };
    let mut parts = vec![];
    if l.waiting > 0 {
        parts.push(format!("{} need{} you", tasks(l.waiting), if l.waiting == 1 { "s" } else { "" }));
    }
    if l.working > 0 {
        parts.push(format!("{} in progress", tasks(l.working)));
    }
    if l.queued > 0 {
        parts.push(format!("{} queued", l.queued));
    }
    if l.paused {
        parts.push("paused".into());
    }
    if parts.is_empty() { "Nothing is running".into() } else { parts.join(", ") }
}

fn menu(app: &AppHandle, l: &Look) -> tauri::Result<Menu<tauri::Wry>> {
    let m = Menu::new(app)?;
    let add = |id: &str, text: &str, on: bool, keys: Option<&str>| m.append(&MenuItem::with_id(app, id, text, on, keys)?);
    let line = || m.append(&PredefinedMenuItem::separator(app)?);
    let keys = (*app.state::<Bar>().keys.lock().unwrap() == Keys::On).then_some(KEYS);
    add("new", "New Task…", true, keys)?;
    line()?;
    for (name, rows, all) in [("Needs You", &l.needs, l.waiting), ("In Progress", &l.works, l.working)] {
        if all > 0 {
            add(&format!("head:{name}"), name, false, None)?;
            for r in rows {
                add(&format!("run:{}", r.id), &r.text, true, None)?;
            }
            if all > rows.len() {
                add("open", &format!("{} more…", all - rows.len()), true, None)?;
            }
            line()?;
        }
    }
    if l.waiting + l.working == 0 {
        add("head:none", "Nothing is running", false, None)?;
        line()?;
    }
    if l.paused {
        add("resume", "Resume", true, None)?;
    } else {
        add("pause", "Stop All and Pause", true, None)?;
    }
    add("open", "Open Tota", true, None)?;
    line()?;
    add("quit", "Quit Tota", true, None)?;
    Ok(m)
}

fn picture(l: &Look) -> tauri::Result<Image<'static>> {
    let bytes: &[u8] = if cfg!(target_os = "macos") {
        // The number beside it says how many wait.
        if l.working > 0 { include_bytes!("../icons/tray/mac-busy.png") } else { include_bytes!("../icons/tray/mac.png") }
    } else if l.waiting > 0 {
        include_bytes!("../icons/tray/needs.png")
    } else if l.working > 0 {
        include_bytes!("../icons/tray/busy.png")
    } else {
        include_bytes!("../icons/tray/idle.png")
    };
    Image::from_bytes(bytes)
}

fn show(app: &AppHandle, l: &Look) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_badge_count((l.waiting > 0).then_some(l.waiting as i64));
    }
    let bar = app.state::<Bar>();
    let mut icon = bar.icon.lock().unwrap();
    if !l.shown {
        if let Some(i) = icon.as_ref() {
            i.set_visible(false)?;
        }
        return Ok(());
    }
    if icon.is_none() {
        *icon = Some(TrayIconBuilder::with_id("tota").icon(picture(l)?).icon_as_template(cfg!(target_os = "macos")).show_menu_on_left_click(true).build(app)?);
    }
    let i = icon.as_ref().expect("just made");
    i.set_icon_with_as_template(Some(picture(l)?), cfg!(target_os = "macos"))?;
    i.set_menu(Some(menu(app, l)?))?;
    i.set_tooltip(Some(format!("Tota: {}", summary(l))))?;
    if cfg!(target_os = "macos") {
        i.set_title((l.waiting > 0).then(|| l.waiting.to_string()))?;
    }
    i.set_visible(true)
}

/// The next look at the menu makes a new one.
pub fn changed(app: &AppHandle) {
    if let Some(b) = app.try_state::<Bar>() {
        b.stale.store(true, Ordering::Relaxed);
    }
}

pub fn setup(app: &AppHandle, e: Arc<Engine>) -> tauri::Result<()> {
    app.manage(Bar { stale: AtomicBool::new(true), ..Default::default() });
    app.on_menu_event(|app, ev| on_menu(app, ev.id().as_ref()));
    #[cfg(target_os = "macos")]
    ask_before_quitting(app)?;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut last: Option<(Look, Keys)> = None;
        loop {
            if app.state::<Bar>().stale.swap(false, Ordering::Relaxed) {
                let keys = listen(&app, e.config().quick_keys);
                let now = (look(&e), keys);
                // A menu that is open closes when it is replaced, so only for a reason.
                if last.as_ref() != Some(&now) {
                    if let Err(why) = show(&app, &now.0) {
                        eprintln!("tota: the menu bar icon: {why}");
                    }
                    last = Some(now);
                }
            }
            tokio::time::sleep(EVERY).await;
        }
    });
    Ok(())
}

/// Turns the shortcut on or off.
fn listen(app: &AppHandle, on: bool) -> Keys {
    let bar = app.state::<Bar>();
    let mut now = bar.keys.lock().unwrap();
    if on && *now != Keys::On {
        let heard = app.global_shortcut().on_shortcut(KEYS, |app, _, ev| {
            if ev.state() == ShortcutState::Pressed {
                quick(app, true);
            }
        });
        *now = if heard.is_ok() { Keys::On } else { Keys::Taken };
    } else if !on {
        if *now == Keys::On {
            let _ = app.global_shortcut().unregister(KEYS);
        }
        *now = Keys::Off;
    }
    *now
}

/// For the settings: the shortcut, and whether another app has it.
pub fn keys(app: &AppHandle) -> serde_json::Value {
    let taken = app.try_state::<Bar>().is_some_and(|b| *b.keys.lock().unwrap() == Keys::Taken);
    json!({ "keys": KEYS, "taken": taken })
}

fn on_menu(app: &AppHandle, id: &str) {
    let e = app.state::<Arc<Engine>>().inner().clone();
    match id {
        "new" => quick(app, false),
        "open" => open(app),
        "pause" => e.set_paused(true),
        "resume" => e.set_paused(false),
        "quit" => quit(app),
        _ => {
            if let Some(run) = id.strip_prefix("run:") {
                open_at(app, Wanted::Run(run.into()));
            }
        }
    }
}

/// Bring the window back, at a task or at the box for a new one.
pub fn open_at(app: &AppHandle, what: Wanted) {
    *app.state::<Bar>().wanted.lock().unwrap() = Some(what);
    open(app);
    let _ = app.emit_to("main", "tota:wanted", ());
}

pub fn wanted(app: &AppHandle) -> Option<Wanted> {
    app.state::<Bar>().wanted.lock().unwrap().take()
}

/// Bring the window back.
pub fn open(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        app.state::<Bar>().hiding.store(false, Ordering::Relaxed);
        front(app, &w);
    }
}

fn front(app: &AppHandle, w: &WebviewWindow) {
    #[cfg(target_os = "macos")]
    let _ = app.show();
    #[cfg(not(target_os = "macos"))]
    let _ = app;
    let _ = w.show();
    let _ = w.unminimize();
    let _ = w.set_focus();
}

/// The small box for a new task. The shortcut also puts it away again.
fn quick(app: &AppHandle, toggle: bool) {
    let app = app.clone();
    // Making a window right in an event can hang on Windows.
    tauri::async_runtime::spawn(async move {
        let e = app.state::<Arc<Engine>>().inner().clone();
        if e.config().recent_workspaces.is_empty() {
            return open_at(&app, Wanted::New);
        }
        if let Some(w) = app.get_webview_window("quick") {
            if toggle && w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) {
                put_away(&app);
            } else {
                front(&app, &w);
            }
            return;
        }
        let w = WebviewWindowBuilder::new(&app, "quick", WebviewUrl::App("index.html?quick".into()))
            .title("New task")
            .inner_size(640.0, 360.0)
            .resizable(false)
            .minimizable(false)
            .maximizable(false)
            .always_on_top(true)
            .visible_on_all_workspaces(true)
            .skip_taskbar(true)
            .disable_drag_drop_handler()
            .center();
        #[cfg(target_os = "macos")]
        let w = w.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true);
        match w.build() {
            Ok(w) => front(&app, &w),
            Err(why) => eprintln!("tota: the box for a new task: {why}"),
        }
    });
}

pub fn put_away(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("quick") {
        let _ = w.hide();
    }
    // The app they were in comes back to the front.
    #[cfg(target_os = "macos")]
    if !app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false)) {
        let _ = app.hide();
    }
}

/// The close button of a window. Tota goes on, unless the user turned that off.
pub fn close(app: &AppHandle, window: &str) {
    if window != "main" {
        return put_away(app);
    }
    let e = app.state::<Arc<Engine>>();
    // Without an icon there would be no way back to it.
    if !e.config().menu_bar || app.state::<Bar>().icon.lock().unwrap().is_none() {
        return quit(app);
    }
    let Some(w) = app.get_webview_window("main") else { return };
    if w.is_fullscreen().unwrap_or(false) {
        // Or it leaves an empty black screen behind.
        let _ = w.set_fullscreen(false);
        app.state::<Bar>().hiding.store(true, Ordering::Relaxed);
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(900)).await;
            // Unless it was opened again in the meantime.
            if app.state::<Bar>().hiding.swap(false, Ordering::Relaxed) {
                let _ = w.hide();
            }
        });
    } else {
        let _ = w.hide();
    }
    // Said once, as it is not what every app does.
    let told = e.paths.home.join("menu-bar-told");
    if !told.exists() {
        let _ = std::fs::write(told, "");
        let body = if cfg!(target_os = "macos") {
            "It is in the menu bar now. Choose Quit Tota there to stop it."
        } else {
            "It is in the system tray now. Choose Quit Tota there to stop it, or start Tota again to bring the window back."
        };
        let _ = app.notification().builder().title("Tota keeps working").body(body).show();
    }
}

fn working(app: &AppHandle) -> usize {
    look(&app.state::<Arc<Engine>>()).working
}

/// Quits, after asking if that cuts something off.
pub fn quit(app: &AppHandle) {
    let busy = working(app);
    if busy == 0 {
        return app.exit(0);
    }
    if app.state::<Bar>().leaving.swap(true, Ordering::Relaxed) {
        return;
    }
    let what = if busy == 1 { "1 task is still in progress. It stops".to_string() } else { format!("{busy} tasks are still in progress. They stop") };
    let me = app.clone();
    app.dialog()
        .message(format!("{what} when you quit. You can pick up where it left off later."))
        .title("Quit Tota?")
        .buttons(MessageDialogButtons::OkCancelCustom("Quit".into(), "Keep Working".into()))
        .show(move |yes| {
            me.state::<Bar>().leaving.store(false, Ordering::Relaxed);
            if yes {
                me.exit(0);
            }
        });
}

/// The usual Quit in the app's own menu ends it at once.
#[cfg(target_os = "macos")]
fn ask_before_quitting(app: &AppHandle) -> tauri::Result<()> {
    let menu = Menu::default(app)?;
    if let Some(first) = menu.items()?.first().and_then(|i| i.as_submenu().cloned()) {
        if let Some(last) = first.items()?.last() {
            first.remove(last as &dyn IsMenuItem<_>)?;
        }
        first.append(&MenuItem::with_id(app, "quit", "Quit Tota", true, Some("Cmd+Q"))?)?;
    }
    app.set_menu(menu)?;
    dock::ask_too(app);
    Ok(())
}

/// Quit in the Dock, and logging out, ask the app's delegate. Tauri's has no answer, so they would end it at once.
#[cfg(target_os = "macos")]
mod dock {
    use super::*;
    use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
    use objc2::{class, ffi, msg_send, sel};
    use std::sync::OnceLock;

    static APP: OnceLock<AppHandle> = OnceLock::new();
    const CANCEL: usize = 0;
    const NOW: usize = 1;

    extern "C-unwind" fn should_terminate(_: *mut AnyObject, _: Sel, _: *mut AnyObject) -> usize {
        match APP.get() {
            Some(app) if working(app) > 0 => {
                quit(app);
                CANCEL
            }
            _ => NOW,
        }
    }

    pub fn ask_too(app: &AppHandle) {
        if APP.set(app.clone()).is_err() {
            return;
        }
        // SAFETY: runs on the main thread during setup, when the delegate exists. The function has the signature of
        // applicationShouldTerminate:, which "Q@:@" describes. If the class has the method by then, nothing changes.
        unsafe {
            let ns: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let delegate: *mut AnyObject = msg_send![ns, delegate];
            if let Some(d) = delegate.as_ref() {
                let f: extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> usize = should_terminate;
                let f: Imp = std::mem::transmute(f);
                ffi::class_addMethod(d.class() as *const AnyClass as *mut AnyClass, sel!(applicationShouldTerminate:), f, c"Q@:@".as_ptr());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_and_the_window_agree_on_what_needs_the_user() {
        let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!("../../tests/needs.json")).unwrap();
        assert!(cases.len() > 20);
        for c in cases {
            let r: Run = serde_json::from_value(json!({ "id": "r", "title": "T", "mode": "code", "workspace": "/p", "createdAt": 0, "updatedAt": 0 }).as_object().unwrap().iter().chain(c["run"].as_object().unwrap()).map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap();
            assert_eq!(needs(&r), c["needs"].as_str(), "{c}");
        }
    }

    #[test]
    fn a_title_takes_one_row() {
        assert_eq!(label("Fix\nthe  login & signup"), "Fix the login && signup");
        let long = label(&"Ümläut & more ".repeat(9));
        assert!(long.replace("&&", "&").chars().count() <= MOST && long.ends_with('…') && !long.contains('\n'), "{long}");
    }

    #[test]
    fn the_tooltip_says_what_goes_on() {
        let l = |waiting, working, paused| summary(&Look { needs: vec![], works: vec![], waiting, working, queued: 0, paused, shown: true });
        assert_eq!(l(0, 0, false), "Nothing is running");
        assert_eq!(l(1, 2, false), "1 task needs you, 2 tasks in progress");
        assert_eq!(l(3, 0, true), "3 tasks need you, paused");
    }
}
