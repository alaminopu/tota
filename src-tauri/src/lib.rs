pub mod again;
pub mod care;
pub mod claude_code;
pub mod day;
pub mod desk;
pub mod engine;
pub mod flow;
pub mod workflow;
pub mod git;
pub mod gitlab;
pub mod howto;
pub mod integrations;
#[cfg(windows)]
mod job;
pub mod jira;
pub mod line;
pub mod manage;
pub mod mcp;
pub mod pi_config;
pub mod pr;
pub mod proof;
pub mod proposals;
pub mod research;
pub mod routines;
pub mod sentry;
pub mod shared;
pub mod slack;
pub mod store;
pub mod term;
pub mod own;
pub mod pages;
pub mod plan;
pub mod threads;
pub mod tray;
pub mod tryout;
pub mod util;
pub mod warm;

use engine::{Engine, PublishRequest, StartRequest};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use store::*;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;

type Eng<'a> = State<'a, Arc<Engine>>;
type Res<T> = Result<T, String>;

#[tauri::command]
async fn boot(e: Eng<'_>) -> Res<Value> {
    Ok(json!({
        "config": e.config(),
        "routines": e.routines(),
        "howto": howto::all(&e),
        "shared": shared::all(&e),
        "runs": e.list_runs(),
        "paused": e.paused(),
        "spentToday": e.spent_today(),
        "secrets": secret_state(&e),
        "platform": std::env::consts::OS,
        "home": e.paths.home,
    }))
}

/// Tokens never go to the UI, only whether they are set and for which server.
fn secret_state(e: &Engine) -> Value {
    let s = e.secrets();
    json!({ "slack": !s.slack_token.is_empty(), "slackAs": integrations::slack_as(&s.slack_token), "linear": !s.linear_api_key.is_empty(), "jira": !s.jira.token.is_empty(), "gitlab": !s.gitlab.token.is_empty(), "gitlabHost": s.gitlab.host, "sentry": !s.sentry.token.is_empty(), "calendar": !s.calendar_url.is_empty() })
}

#[tauri::command]
async fn save_config(app: AppHandle, e: Eng<'_>, config: Config) -> Res<Value> {
    let (saved, value) = e.offer_config(config)?;
    tray::changed(&app);
    Ok(json!({ "saved": saved, "value": value }))
}

#[tauri::command]
fn quick_keys(app: AppHandle) -> Value {
    tray::keys(&app)
}

#[tauri::command]
fn close_quick(app: AppHandle) {
    tray::put_away(&app);
}

#[tauri::command]
fn wanted(app: AppHandle) -> Option<tray::Wanted> {
    tray::wanted(&app)
}

/// From the small window: show a task in the large one.
#[tauri::command]
fn open_in_window(app: AppHandle, id: String) {
    tray::put_away(&app);
    tray::open_at(&app, tray::Wanted::Run(id));
}

#[tauri::command]
async fn undo_change(e: Eng<'_>, id: String, message: String) -> Res<()> {
    own::undo(&e, &id, &message).await
}

#[tauri::command]
async fn save_howto(e: Eng<'_>, workspace: String, change: Value) -> Res<()> {
    howto::edit(&e, &workspace, &change)
}

#[tauri::command]
async fn set_up_project(e: Eng<'_>, workspace: String, auto: bool) -> Res<Option<Run>> {
    howto::begin(&e, &workspace, auto).await
}

#[tauri::command]
async fn save_secret(e: Eng<'_>, name: String, value: String) -> Res<Value> {
    let value = value.trim().to_string();
    match name.as_str() {
        "slack" => {
            let me = integrations::slack_save(&e, &value).await?;
            connect_slack_tools(&e);
            let mut v = secret_state(&e);
            v["slackMe"] = json!(me);
            return Ok(v);
        }
        "linear" => e.update_secrets(|s| s.linear_api_key = value)?,
        "gitlab" => {
            let login = if value.is_empty() {
                store::GitlabLogin::default()
            } else {
                let v: store::GitlabLogin = serde_json::from_str(&value).map_err(|e| e.to_string())?;
                gitlab::check(&v.host, &v.token).await?
            };
            e.update_secrets(|s| s.gitlab = login)?;
        }
        "sentry" => {
            let login = if value.is_empty() {
                store::SentryLogin::default()
            } else {
                let v: store::SentryLogin = serde_json::from_str(&value).map_err(|e| e.to_string())?;
                sentry::check(&v.host, &v.org, &v.token).await?
            };
            e.update_secrets(|s| s.sentry = login)?;
        }
        "jira" => {
            let login = if value.is_empty() {
                store::JiraLogin::default()
            } else {
                let v: store::JiraLogin = serde_json::from_str(&value).map_err(|e| e.to_string())?;
                jira::check(&v.site, &v.email, &v.token).await?
            };
            e.update_secrets(|s| s.jira = login)?;
        }
        "calendar" => {
            day::check_link(&value).await?;
            e.update_secrets(|s| s.calendar_url = value)?;
        }
        _ => return Err("Unknown setting.".into()),
    }
    Ok(secret_state(&e))
}

/// In the background: the page shows how it went.
fn connect_slack_tools(e: &Arc<Engine>) {
    if let Some(id) = e.mcp.preset("slack").map(|s| s.id) {
        let mcp = e.mcp.clone();
        tauri::async_runtime::spawn(async move { mcp.connect(&id).await });
    }
}

#[tauri::command]
async fn add_slack_tools(e: Eng<'_>) -> Res<()> {
    integrations::slack_tools(&e).await?;
    connect_slack_tools(&e);
    Ok(())
}

#[tauri::command]
async fn inspect_workspace(e: Eng<'_>, path: String) -> Res<git::Workspace> {
    let ws = git::inspect(&path).await;
    if ws.has_commits {
        shared::look(&e, &ws.path).await;
    }
    Ok(ws)
}

/// The user's word on a workflow the project shares, for exactly the content they were `shown`. None: that it is gone.
#[tauri::command]
async fn answer_shared(e: Eng<'_>, workspace: String, id: String, shown: Option<workflow::Workflow>, yes: bool) -> Res<()> {
    shared::answer(&e, &workspace, &id, shown, yes)
}

#[tauri::command]
async fn pick_folder(app: AppHandle) -> Res<Option<String>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().set_title("Choose a project").pick_folder(move |p| {
        let _ = tx.send(p);
    });
    let picked = rx.await.map_err(|e| e.to_string())?;
    Ok(picked.and_then(|p| p.into_path().ok()).map(|p| p.display().to_string()))
}

#[tauri::command]
async fn save_agents_md(path: String, content: String) -> Res<()> {
    if !Path::new(&path).is_dir() {
        return Err("Folder not found.".into());
    }
    util::write_atomic(&Path::new(&path).join("AGENTS.md"), &content, false)
}

#[tauri::command]
async fn get_run(e: Eng<'_>, id: String) -> Res<Run> {
    e.get_run(&id)
}

#[tauri::command]
async fn start_run(e: Eng<'_>, req: StartRequest) -> Res<Run> {
    e.start(req).await
}

/// What a read-only task may do from its next message on.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Edits {
    plan_first: bool,
    autopilot: bool,
    no_ask: bool,
    include_uncommitted: bool,
}

#[tauri::command]
async fn send_message(e: Eng<'_>, id: String, text: String, edits: Option<Edits>, pictures: Option<Vec<String>>) -> Res<()> {
    if let Some(may) = edits {
        e.allow_edits(&id, may.plan_first, may.autopilot, may.include_uncommitted).await?;
        e.set_access(&id, may.autopilot, may.no_ask).await?;
    }
    e.send_with(&id, &text, &pictures.unwrap_or_default())
}

#[tauri::command]
async fn try_again(e: Eng<'_>, id: String, model: Option<String>) -> Res<()> {
    e.try_again(&id, model.as_deref()).await
}

#[tauri::command]
async fn set_access(e: Eng<'_>, id: String, autopilot: bool, no_ask: bool) -> Res<()> {
    e.set_access(&id, autopilot, no_ask).await
}

#[tauri::command]
async fn look_after(e: Eng<'_>, id: String, on: bool) -> Res<()> {
    care::set(&e, &id, on).await
}

/// What to do with a task in the queue: `now`, `remove`, or `order` with the ids of its project's queue.
#[tauri::command]
async fn change_queue(e: Eng<'_>, op: String, ids: Vec<String>) -> Res<()> {
    let one = ids.first().cloned().unwrap_or_default();
    match op.as_str() {
        "now" => line::start_now(&e, &one),
        "remove" => line::remove(&e, &one).await,
        _ => line::order(&e, &ids),
    }
}

/// Start the ticked parts of a research, in the project's queue.
#[tauri::command]
async fn start_parts(e: Eng<'_>, id: String, parts: Vec<String>) -> Res<()> {
    research::start(&e, &id, &parts).await
}

#[tauri::command]
async fn save_part(e: Eng<'_>, id: String, part: Part) -> Res<()> {
    research::save(&e, &id, part).await
}

#[tauri::command]
async fn remove_part(e: Eng<'_>, id: String, part: String) -> Res<()> {
    research::remove(&e, &id, &part).await
}

#[tauri::command]
async fn skip_step(e: Eng<'_>, id: String) -> Res<()> {
    e.skip(&id)
}

#[tauri::command]
async fn stop_run(e: Eng<'_>, id: String) -> Res<()> {
    e.stop(&id);
    Ok(())
}

#[tauri::command]
async fn answer_gate(e: Eng<'_>, id: String, gate: String, response: Value) -> Res<()> {
    e.answer(&id, &gate, response)
}

#[tauri::command]
async fn set_paused(e: Eng<'_>, paused: bool) -> Res<()> {
    e.set_paused(paused);
    Ok(())
}

#[tauri::command]
async fn get_changes(e: Eng<'_>, id: String, outgoing: bool) -> Res<git::Changes> {
    e.changes(&id, outgoing).await
}

#[tauri::command]
async fn get_run_file(e: Eng<'_>, id: String, tree: String, path: String) -> Res<String> {
    e.file(&id, &tree, &path).await
}

#[tauri::command]
async fn open_term(e: Eng<'_>, id: String, cols: u16, rows: u16, again: bool) -> Res<term::Shown> {
    e.term_open(&id, cols, rows, again)
}

#[tauri::command]
fn write_term(e: Eng<'_>, id: String, key: u64, text: String) -> Res<()> {
    e.term_write(&id, key, &text)
}

#[tauri::command]
fn resize_term(e: Eng<'_>, id: String, cols: u16, rows: u16) {
    e.term_resize(&id, cols, rows)
}

#[tauri::command]
async fn get_picture(e: Eng<'_>, id: String, name: String) -> Res<String> {
    e.picture(&id, &name)
}

#[tauri::command]
async fn get_shot(e: Eng<'_>, id: String, message: String) -> Res<String> {
    e.shot(&id, &message)
}

#[tauri::command]
async fn get_page(e: Eng<'_>, id: String, message: String) -> Res<String> {
    e.page(&id, &message)
}

#[tauri::command]
async fn get_pr(e: Eng<'_>, workspace: String, url: String) -> Res<pr::PrView> {
    pr::view(&e, &url, Path::new(&workspace)).await
}

#[tauri::command]
async fn post_pr_review(e: Eng<'_>, req: pr::ReviewPost) -> Res<String> {
    proposals::post_review(&e, req).await
}

#[tauri::command]
async fn get_pr_file(e: Eng<'_>, workspace: String, url: String, sha: String, path: String) -> Res<String> {
    pr::file(&e, &url, &sha, &path, Path::new(&workspace)).await
}

#[tauri::command]
async fn apply_run(e: Eng<'_>, id: String, tree: String) -> Res<()> {
    e.apply(&id, &tree).await
}

#[tauri::command]
async fn publish_run(e: Eng<'_>, req: PublishRequest) -> Res<Value> {
    let (pr, warning) = e.publish(req).await?;
    Ok(json!({ "pr": pr, "warning": warning }))
}

#[tauri::command]
async fn pr_target(e: Eng<'_>, id: String) -> Res<Option<git::Target>> {
    e.pr_target(&id).await
}

#[tauri::command]
async fn post_review(e: Eng<'_>, id: String, body: String) -> Res<()> {
    e.post_review(&id, &body).await
}

#[tauri::command]
async fn discard_run(e: Eng<'_>, id: String) -> Res<()> {
    e.discard(&id).await
}

#[tauri::command]
async fn mark_seen(e: Eng<'_>, ids: Vec<String>) -> Res<()> {
    e.mark_seen(&ids);
    Ok(())
}

#[tauri::command]
async fn archive_runs(e: Eng<'_>, ids: Vec<String>, on: bool) -> Res<()> {
    e.archive(&ids, on);
    Ok(())
}

#[tauri::command]
async fn delete_run(e: Eng<'_>, id: String) -> Res<()> {
    e.delete(&id).await
}

#[tauri::command]
async fn refresh_prs(e: Eng<'_>) -> Res<()> {
    e.refresh_prs().await;
    Ok(())
}

#[tauri::command]
async fn fetch_inbox(e: Eng<'_>, workspace: String) -> Res<integrations::Inbox> {
    Ok(integrations::inbox(&e, &workspace).await)
}

#[tauri::command]
async fn get_desk(e: Eng<'_>) -> Res<desk::Desk> {
    Ok(desk::current(&e))
}

#[tauri::command]
async fn refresh_desk(e: Eng<'_>) -> Res<()> {
    desk::refresh(&e).await;
    Ok(())
}

/// Start the work for one item now, whatever the settings say.
#[tauri::command]
async fn start_desk_item(e: Eng<'_>, key: String) -> Res<Run> {
    desk::start(&e, &key).await
}

#[tauri::command]
async fn clear_plan(e: Eng<'_>) -> Res<()> {
    desk::set_plan(&e, None)
}

/// Tick a follow-up off (`done`), take that back (`open`), or take a note away (`remove`).
#[tauri::command]
async fn change_note(e: Eng<'_>, id: String, op: String) -> Res<()> {
    desk::brief::change_note(&e, &id, &op)
}

#[tauri::command]
async fn dismiss_desk_item(e: Eng<'_>, key: String, away: bool) -> Res<()> {
    desk::dismiss(&e, &key, away)
}

#[tauri::command]
async fn slack_people(e: Eng<'_>) -> Res<Vec<integrations::Person>> {
    integrations::slack_people(&e).await
}

#[tauri::command]
async fn send_proposal(e: Eng<'_>, id: String, proposal: String, title: String, body: String) -> Res<Proposal> {
    proposals::send(&e, &id, &proposal, &title, &body).await
}

#[tauri::command]
async fn dismiss_proposal(e: Eng<'_>, id: String, proposal: String) -> Res<()> {
    proposals::dismiss(&e, &id, &proposal)
}

#[tauri::command]
async fn get_day(e: Eng<'_>, date: String) -> Res<day::Day> {
    day::day(&e, &date).await
}

#[tauri::command]
async fn slack_channels(e: Eng<'_>) -> Res<Vec<integrations::Channel>> {
    integrations::slack_channels(&e).await
}

#[tauri::command]
async fn slack_reply(e: Eng<'_>, channel: String, thread: String, text: String) -> Res<()> {
    if text.trim().is_empty() {
        return Err("Write a reply first.".into());
    }
    integrations::slack_post(&e, &channel, &thread, text.trim()).await?;
    e.audit("slack_reply", text.trim(), None);
    Ok(())
}

#[tauri::command]
async fn save_routine(e: Eng<'_>, routine: Routine) -> Res<()> {
    routines::validate(&routine)?;
    e.update_routines(|all| drop(routines::put(all, routine)))
}

#[tauri::command]
async fn delete_routine(e: Eng<'_>, id: String) -> Res<()> {
    e.update_routines(|all| all.retain(|r| r.id != id))
}

#[tauri::command]
async fn run_routine(e: Eng<'_>, id: String) -> Res<Run> {
    routines::run_now(&e, &id).await
}

#[tauri::command]
async fn activity(e: Eng<'_>) -> Res<Value> {
    Ok(json!({
        "spend": e.spend_by_day(),
        "audit": read_audit(&e.paths, 200),
        "spentToday": e.spent_today(),
    }))
}

#[tauri::command]
async fn get_pi_config() -> Res<pi_config::PiConfig> {
    Ok(pi_config::get_pi_config().await)
}

#[tauri::command]
async fn save_pi_settings(provider: String, model: String, thinking_level: String) -> Res<()> {
    pi_config::save_pi_settings(&provider, &model, &thinking_level)
}

#[tauri::command]
async fn save_pi_api_key(provider: String, api_key: String) -> Res<()> {
    pi_config::save_pi_api_key(&provider, &api_key)
}

#[tauri::command]
async fn test_pi_connection(provider: String, model: String) -> Res<pi_config::PiTestResult> {
    if provider == "claude-code" {
        return Ok(claude_code::test(model.trim()).await);
    }
    let cwd = pi_config::pi_agent_dir().display().to_string();
    let model = match model.trim() {
        "" => pi_config::automatic_model().await.ok_or("No model is ready yet. Sign in or add an API key first.")?,
        m => format!("{provider}/{m}"),
    };
    let (provider, model) = model.split_once('/').unwrap_or((&provider, &model));
    Ok(pi_config::test_pi_connection(&cwd, Some(provider), Some(model), None).await)
}

#[tauri::command]
async fn remove_pi_provider(provider: String) -> Res<()> {
    pi_config::remove_provider(&provider)
}

/// Only one sign-in at a time; starting or cancelling ends the one before.
#[derive(Default)]
struct PlanLogin(std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>);

#[tauri::command]
async fn pi_sign_in(app: AppHandle, login: State<'_, PlanLogin>, provider: String) -> Res<()> {
    let (stop, stopped) = tokio::sync::oneshot::channel();
    *login.0.lock().unwrap() = Some(stop);
    let show = |url: &str, code: &str| {
        let _ = app.emit("tota:sign-in", json!({ "provider": provider, "url": url, "instructions": code }));
        let _ = app.opener().open_url(url, None::<&str>);
    };
    tokio::select! {
        r = pi_config::sign_in(&provider, show) => r,
        _ = stopped => Err("Sign-in was cancelled.".into()),
    }
}

#[tauri::command]
async fn cancel_pi_sign_in(login: State<'_, PlanLogin>) -> Res<()> {
    login.0.lock().unwrap().take();
    Ok(())
}

#[tauri::command]
async fn list_integrations(e: Eng<'_>) -> Res<Value> {
    Ok(e.mcp.list())
}

#[tauri::command]
async fn save_integration(e: Eng<'_>, server: mcp::Server, auth: Option<mcp::Auth>) -> Res<mcp::Server> {
    e.mcp.save(server, auth).await
}

#[tauri::command]
async fn remove_integration(e: Eng<'_>, id: String) -> Res<()> {
    e.mcp.remove(&id).await
}

#[tauri::command]
async fn connect_integration(e: Eng<'_>, id: String) -> Res<()> {
    e.mcp.connect(&id).await
}

#[tauri::command]
async fn sign_in_integration(app: AppHandle, e: Eng<'_>, id: String) -> Res<()> {
    e.mcp.login(&id, |url| app.opener().open_url(url, None::<&str>).map_err(|e| format!("Could not open the browser: {e}"))).await
}

#[tauri::command]
async fn cancel_integration_sign_in(e: Eng<'_>, id: String) -> Res<()> {
    e.mcp.cancel_login(&id);
    Ok(())
}

/// Open a run's folder in the user's editor, terminal or file manager, or one of its files in the editor.
#[tauri::command]
async fn open_run(e: Eng<'_>, id: String, target: String, path: Option<String>, line: Option<u32>) -> Res<()> {
    let r = e.get_run(&id)?;
    let dir = r.worktree.unwrap_or(r.workspace);
    let cwd = Path::new(&dir);
    if !cwd.is_dir() {
        return Err("That folder no longer exists.".into());
    }
    if target == "editor" {
        let file = match path {
            // The agent may have left a link that leads out of its folder.
            Some(p) => {
                let inside = util::real_path(&cwd.join(p)).ok().filter(|f| util::real_path(cwd).is_ok_and(|d| f.starts_with(d)));
                Some(inside.ok_or("That file is no longer there.")?.display().to_string())
            }
            None => None,
        };
        for bin in ["cursor", "code", "zed", "subl", "idea"] {
            // Editors install a `.cmd` launcher on Windows.
            let args = editor_args(bin, &dir, file.as_deref(), line);
            let bin = if cfg!(windows) { format!("{bin}.cmd") } else { bin.to_string() };
            if util::run(&bin, &args.iter().map(String::as_str).collect::<Vec<_>>(), cwd).await.is_ok() {
                return Ok(());
            }
        }
        return Err("No editor command found. Install the `code`, `cursor` or `zed` shell command.".into());
    }
    let (bin, args): (&str, Vec<&str>) = match (std::env::consts::OS, target.as_str()) {
        ("macos", "terminal") => ("open", vec!["-a", "Terminal", &dir]),
        ("macos", _) => ("open", vec![&dir]),
        ("windows", "terminal") => ("cmd", vec!["/C", "start", "cmd"]),
        ("windows", _) => ("explorer", vec![&dir]),
        (_, "terminal") => ("x-terminal-emulator", vec![]),
        _ => ("xdg-open", vec![&dir]),
    };
    if cfg!(target_os = "macos") {
        return util::run(bin, &args, cwd).await.map(|_| ());
    }
    // Don't wait: a Linux terminal runs until closed, and Explorer's exit code
    // says "failed" even when it worked.
    let child = util::command(bin).args(&args).current_dir(cwd).spawn();
    child.map(|_| ()).map_err(|e| format!("Could not run `{bin}`: {e}"))
}

/// Every editor has its own way to say which line.
fn editor_args(editor: &str, dir: &str, file: Option<&str>, line: Option<u32>) -> Vec<String> {
    let Some(file) = file else { return vec![dir.into()] };
    let n = line.unwrap_or(1).to_string();
    match editor {
        "cursor" | "code" => vec![dir.into(), "-g".into(), format!("{file}:{n}")],
        "idea" => vec!["--line".into(), n, file.into()],
        _ => vec![dir.into(), format!("{file}:{n}")],
    }
}

fn deliver(app: &AppHandle, event: &str, payload: Value) {
    if event == "tota:notify" {
        let focused = app.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false));
        if !focused {
            let s = |k: &str| payload[k].as_str().unwrap_or("").to_string();
            let _ = app.notification().builder().title(s("title")).body(s("body")).show();
        }
        return;
    }
    if matches!(event, "tota:run" | "tota:run-deleted" | "tota:paused" | "tota:config") {
        tray::changed(app);
    }
    let _ = app.emit(event, payload);
}

pub fn run() {
    util::init_path();
    let builder = tauri::Builder::default();
    // Two of them would work on the same tasks. Starting it again brings back the window of the first.
    #[cfg(not(target_os = "macos"))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| tray::open(app)));
    builder
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let engine = Engine::new(Paths::default_home(), Arc::new(move |ev, p| deliver(&handle, ev, p)));
            app.manage(engine.clone());
            app.manage(PlanLogin::default());
            tray::setup(app.handle(), engine.clone())?;
            let mcp = engine.mcp.clone();
            tauri::async_runtime::spawn(async move { mcp.connect_all().await });
            tauri::async_runtime::spawn(async move { routines::spawn(engine) });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            boot, save_config, quick_keys, close_quick, open_in_window, wanted, undo_change, save_howto, set_up_project, answer_shared, save_secret, add_slack_tools, inspect_workspace, pick_folder, save_agents_md, get_run, start_run,
            send_message, start_parts, save_part, remove_part, skip_step, try_again, set_access, look_after, stop_run, change_queue, answer_gate, set_paused, get_changes, get_run_file, open_term, write_term, resize_term, get_shot, get_picture, get_page, get_pr, get_pr_file, post_pr_review, apply_run, publish_run, pr_target, post_review,
            discard_run, archive_runs, delete_run, mark_seen, refresh_prs, fetch_inbox, get_desk, refresh_desk, start_desk_item, dismiss_desk_item, clear_plan, change_note, slack_people,
            send_proposal, dismiss_proposal, get_day, slack_channels, slack_reply, save_routine,
            delete_routine, run_routine, activity, get_pi_config, save_pi_settings, save_pi_api_key,
            test_pi_connection, open_run, remove_pi_provider, pi_sign_in, cancel_pi_sign_in, list_integrations,
            save_integration, remove_integration, connect_integration, sign_in_integration, cancel_integration_sign_in
        ])
        .build(tauri::generate_context!())
        .expect("error while starting Tota")
        .run(|app, event| {
            use tauri::{RunEvent, WindowEvent};
            match event {
                RunEvent::Exit => app.state::<Arc<Engine>>().kill_all(),
                RunEvent::WindowEvent { label, event: WindowEvent::CloseRequested { api, .. }, .. } => {
                    api.prevent_close();
                    tray::close(app, &label);
                }
                // A click on its icon in the Dock.
                #[cfg(target_os = "macos")]
                RunEvent::Reopen { .. } if !app.get_webview_window("main").is_some_and(|w| w.is_visible().unwrap_or(false)) => tray::open(app),
                _ => {}
            }
        });
}
