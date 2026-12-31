//! What the agent may do with the user's projects, tasks and connections, next to what `own` holds.
//! The same two steps: what it would do is worked out and shown, and done only as it was shown.

use crate::engine::{Engine, StartRequest};
use crate::git::Workspace;
use crate::line;
use crate::mcp::Server;
use crate::own::{Answer, MOVED, Plan, place, project, row, text};
use crate::store::{Change, ChangeRow, Edit, Listed, Run, Status};
use crate::threads;
use crate::util::{home_dir, real_path, truncate};
use serde::Deserialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

/// As many as the window lists.
const PROJECTS: usize = 8;
const LISTED: usize = 60;
/// How many tasks one call may name or make.
const AT_ONCE: usize = 20;

fn ask(change: Change) -> Result<Answer, String> {
    Ok(Answer::Change(Box::new(Plan { ask: true, change })))
}

fn just(change: Change) -> Result<Answer, String> {
    Ok(Answer::Change(Box::new(Plan { ask: false, change })))
}

// ---- projects ---------------------------------------------------------------

/// The folder the agent means, as it is written: `~` is the user's home.
pub fn folder(args: &Value) -> Option<PathBuf> {
    let path = text(args, "path").filter(|p| !p.is_empty())?;
    Some(match path.strip_prefix("~").map(|rest| rest.trim_start_matches(['/', '\\'])) {
        Some(rest) => home_dir().join(rest),
        None => path.into(),
    })
}

/// `found` is what is at the folder, looked up before.
pub(crate) fn projects(e: &Engine, r: &Run, args: &Value, found: Option<Workspace>) -> Result<Answer, String> {
    let c = e.config();
    let all = &c.recent_workspaces;
    match args["op"].as_str().unwrap_or("list") {
        "list" => {
            let runs = e.list_runs();
            let list: Vec<String> = all.iter().map(|p| {
                let mut about = vec![p.clone()];
                if *p == r.workspace { about.push("this one".into()) }
                if !Path::new(p).is_dir() { about.push("its folder is gone".into()) }
                about.push(if crate::howto::of(e, p).is_empty() { "nobody has found out how it runs" } else { "Tota knows how it runs" }.into());
                let busy = runs.iter().filter(|x| x.workspace == *p && x.active() && !x.lined()).count();
                let next = runs.iter().filter(|x| x.workspace == *p && x.lined()).count();
                about.push(format!("{busy} tasks at work, {next} in the queue"));
                let tied: Vec<&str> = c.desk.projects.iter().filter(|(_, to)| *to == p).map(|(k, _)| k.as_str()).collect();
                if !tied.is_empty() { about.push(format!("gets {}", tied.join(", "))) }
                format!("- {}: {}", place(p), about.join("; "))
            }).collect();
            Ok(Answer::Text(if list.is_empty() { "There are no projects.".into() } else { list.join("\n") }))
        }
        "add" => {
            let w = found.ok_or("Give the whole path of the folder.")?;
            let path = PathBuf::from(&w.path);
            if !path.is_absolute() {
                return Err("Give the whole path of the folder.".into());
            }
            if !w.exists {
                return Err(format!("There is no folder at {}.", w.path));
            }
            if real_path(&path).unwrap_or(path).starts_with(real_path(&e.paths.home).unwrap_or(e.paths.home.clone())) {
                return Err("That is Tota's own folder.".into());
            }
            if all.contains(&w.path) {
                return Ok(Answer::Text(format!("{} is already a project.", w.name)));
            }
            if all.len() >= PROJECTS {
                return Err(format!("There are already {PROJECTS} projects, which is the most. One has to go first."));
            }
            let mut rows = vec![row("Folder", "", &w.path)];
            if !w.is_git {
                rows.push(row("Git", "", "None, so tasks can't change files here"));
            }
            if c.set_up_projects && w.is_git {
                rows.push(row("Setup", "", "A task finds out how it runs"));
            }
            let after = Listed { path: w.path, at: 0, ..Default::default() };
            ask(Change { area: "project".into(), op: "add".into(), title: w.name, rows, edit: Edit::Project { before: None, after: Some(after) }, ..Default::default() })
        }
        op @ ("remove" | "set_up") => {
            let name = text(args, "project").filter(|p| !p.is_empty()).ok_or("Say which project, by its name.")?;
            let path = project(e, r, &name)?;
            let at = all.iter().position(|p| *p == path).ok_or("That is not on the list of projects.")?;
            if op == "set_up" {
                if !Path::new(&path).is_dir() {
                    return Err("Its folder is gone.".into());
                }
                let rows = vec![row("Starts", "", "A task that finds out how to install, check and run it")];
                return ask(Change { area: "project".into(), op: "set_up".into(), title: place(&path), rows, fixed: true, edit: Edit::Act { op: "set_up".into(), ids: vec![path] }, ..Default::default() });
            }
            let mut rows = vec![row("Folder", "", &format!("{path} stays as it is"))];
            let keys: Vec<String> = c.desk.projects.iter().filter(|(_, to)| **to == path).map(|(k, _)| k.clone()).collect();
            if !keys.is_empty() {
                rows.push(row("No longer gets", "", &keys.join(", ")));
            }
            let mine: Vec<_> = e.routines().into_iter().filter(|x| x.enabled && x.workspace == path).collect();
            if !mine.is_empty() {
                rows.push(row("Routines switched off", "", &mine.iter().map(|x| x.title.as_str()).collect::<Vec<_>>().join(", ")));
            }
            let busy = e.runs_where(|x| x.workspace == path && x.active()).len();
            if busy > 0 {
                rows.push(row("Tasks that go on", "", &busy.to_string()));
            }
            let before = Listed { active: c.active_workspace == path, path: path.clone(), at, keys, routines: mine.into_iter().map(|x| x.id).collect() };
            ask(Change { area: "project".into(), op: "remove".into(), title: place(&path), rows, edit: Edit::Project { before: Some(before), after: None }, ..Default::default() })
        }
        _ => Err("op is list, add, remove or set_up.".into()),
    }
}

/// Puts a project on the list, with what was taken from it when it was removed.
pub fn enlist(e: &Engine, l: &Listed, new: bool) -> Result<(), String> {
    e.update_config(|c| {
        if c.recent_workspaces.contains(&l.path) {
            return Err(MOVED.to_string());
        }
        if c.recent_workspaces.len() >= PROJECTS {
            return Err(format!("There are already {PROJECTS} projects."));
        }
        c.recent_workspaces.insert(l.at.min(c.recent_workspaces.len()), l.path.clone());
        if c.active_workspace.is_empty() || l.active {
            c.active_workspace = l.path.clone();
        }
        // Only what nobody gave to another project since.
        for k in &l.keys {
            if let Some(to) = c.desk.projects.get_mut(k).filter(|to| to.is_empty()) {
                *to = l.path.clone();
            }
        }
        if new && c.set_up_projects {
            c.workspaces.entry(l.path.clone()).or_default().set_up_due = true;
        }
        Ok(())
    })?;
    e.update_routines(|all| all.iter_mut().filter(|r| l.routines.contains(&r.id) && r.workspace == l.path).for_each(|r| r.enabled = true))
}

/// Takes a project off the list, with everything that would start work in it. Nothing on disk changes.
pub fn delist(e: &Engine, path: &str) -> Result<(), String> {
    if !e.config().recent_workspaces.iter().any(|p| p == path) {
        return Err(MOVED.into());
    }
    e.update_routines(|all| all.iter_mut().filter(|r| r.workspace == path).for_each(|r| r.enabled = false))?;
    e.update_config(|c| {
        c.recent_workspaces.retain(|p| p != path);
        if c.active_workspace == path {
            c.active_workspace = c.recent_workspaces.first().cloned().unwrap_or_default();
        }
        // They wait for the user to choose another, instead of quietly moving to one.
        c.desk.projects.values_mut().filter(|to| *to == path).for_each(String::clear);
        if let Some(w) = c.workspaces.get_mut(path) {
            w.set_up_due = false;
        }
        Ok(())
    })
}

// ---- tasks ------------------------------------------------------------------

/// What a new Code task may do in a project, as the user set it, and how that is said.
pub(crate) fn may_do(e: &Engine, workspace: &str) -> (&'static str, StartRequest) {
    let to = |edits: bool, plan_first: bool, autopilot: bool, no_ask: bool| StartRequest { can_edit: Some(edits), plan_first, autopilot, no_ask, ..Default::default() };
    match e.config().workspaces.get(workspace).map_or("", |w| w.access.as_str()) {
        "read" => ("Code, only reads", to(false, false, false, false)),
        "auto" => ("Code, on Autopilot", to(true, false, true, true)),
        "free" => ("Code, without asking", to(true, false, false, true)),
        "plan" => ("Code, after a plan", to(true, true, false, false)),
        _ => ("Code", to(true, false, false, false)),
    }
}

fn queue_of(e: &Engine, workspace: &str) -> Vec<Run> {
    let mut all = e.runs_where(|r| r.lined() && r.workspace == workspace);
    all.sort_by_key(|r| r.line);
    all
}

/// The tasks to start, as the user reads them.
#[derive(Deserialize)]
struct New {
    #[serde(default)]
    title: String,
    prompt: String,
    #[serde(default)]
    mode: String,
}

pub(crate) fn tasks(e: &Engine, r: &Run, args: &Value) -> Result<Answer, String> {
    let op = args["op"].as_str().unwrap_or("list");
    let named = text(args, "project").filter(|p| !p.is_empty());
    if op == "list" {
        let only = named.map(|p| project(e, r, &p)).transpose()?.unwrap_or_default();
        let old = args["archived"] == true;
        let mut all = e.runs_where(|x| (only.is_empty() || x.workspace == only) && x.archived == old);
        // The queue in its order, the rest with the newest first.
        all.sort_by_key(|x| (!x.lined(), if x.lined() { x.line } else { None }, std::cmp::Reverse(x.updated_at)));
        let mut out: Vec<String> = all.iter().take(LISTED).map(|x| {
            let pr = x.pr.as_ref().map(|p| format!(", pull request #{}", p.number)).unwrap_or_default();
            format!("- {} [{}, {}{pr}{}] {}", x.id, place(&x.workspace), threads::state(x), if x.id == r.id { ", this one" } else { "" }, x.title)
        }).collect();
        if all.len() > LISTED {
            out.push(format!("And {} older ones.", all.len() - LISTED));
        }
        return Ok(Answer::Text(if out.is_empty() { "There are no such tasks.".into() } else { out.join("\n") }));
    }
    if op == "add" {
        let new: Vec<New> = serde_json::from_value(args["tasks"].clone()).map_err(|_| "Give tasks, each with a prompt.")?;
        if new.is_empty() || new.len() > AT_ONCE || new.iter().any(|t| t.prompt.trim().is_empty() || t.prompt.len() > 20_000) {
            return Err(format!("Give 1 to {AT_ONCE} tasks, each with a prompt."));
        }
        if new.iter().any(|t| !matches!(t.mode.as_str(), "" | "code" | "ask")) {
            return Err("mode is code or ask.".into());
        }
        let workspace = project(e, r, &named.unwrap_or_default())?;
        if workspace.is_empty() {
            return Err("A queue belongs to one project. Add them for each.".into());
        }
        e.check_can_run_in(&workspace)?;
        let title = |t: &New| truncate(if t.title.trim().is_empty() { t.prompt.trim().lines().next().unwrap_or("") } else { t.title.trim() }, 200);
        let does = |t: &New| if t.mode == "ask" { "Only reads" } else { may_do(e, &workspace).0 };
        let rows = new.iter().map(|t| row(&title(t), "", does(t))).collect();
        let text = new.iter().map(|t| if new.len() == 1 { t.prompt.trim().to_string() } else { format!("**{}**\n\n{}", title(t), t.prompt.trim()) }).collect::<Vec<_>>().join("\n\n---\n\n");
        // What starts them is made from the arguments again, so it is not kept twice.
        return ask(Change { area: "task".into(), op: "add".into(), title: place(&workspace), rows, text, fixed: true, edit: Edit::Act { op: "add".into(), ids: vec![workspace] }, ..Default::default() });
    }

    let mut ids: Vec<String> = args["ids"].as_array().into_iter().flatten().filter_map(|i| i.as_str()).map(|i| i.trim().to_string()).collect();
    let mut seen = std::collections::HashSet::new();
    ids.retain(|i| seen.insert(i.clone()));
    if ids.is_empty() || ids.len() > AT_ONCE {
        return Err(format!("Give the ids of 1 to {AT_ONCE} tasks. Look them up with op list."));
    }
    let all: Vec<Run> = ids.iter().map(|i| e.get_run(i).map_err(|_| format!("There is no task {i}. Look it up with op list."))).collect::<Result<_, _>>()?;
    if op != "order" && all.iter().any(|x| x.id == r.id) {
        return Err("That is this task. The user does that themself.".into());
    }
    let wrong = |fits: &dyn Fn(&Run) -> bool, why: &str| all.iter().find(|x| !fits(x)).map_or(Ok(()), |x| Err(format!("\u{201c}{}\u{201d} ({}) {why}", x.title, x.id)));
    let at = |x: &Run, to: &str| ChangeRow { at: place(&x.workspace), ..row(&x.title, "", to) };
    let act = |rows: Vec<ChangeRow>| Change { area: "task".into(), op: op.into(), rows, fixed: true, edit: Edit::Act { op: op.into(), ids: ids.clone() }, ..Default::default() };
    match op {
        "order" => {
            wrong(&|x| x.lined(), "is not in the queue.")?;
            wrong(&|x| x.workspace == all[0].workspace, "is in another project. Each has its own queue.")?;
            let before: Vec<Run> = queue_of(e, &all[0].workspace);
            let mut after: Vec<&Run> = all.iter().collect();
            after.extend(before.iter().filter(|b| !ids.contains(&b.id)));
            if before.iter().map(|b| &b.id).eq(after.iter().map(|a| &a.id)) {
                return Ok(Answer::Text("The queue is already in this order.".into()));
            }
            let rows = after.iter().enumerate().map(|(i, x)| row(&x.title, "", &(i + 1).to_string())).collect();
            let edit = Edit::Order { before: before.iter().map(|b| b.id.clone()).collect(), after: after.iter().map(|a| a.id.clone()).collect() };
            just(Change { area: "task".into(), op: op.into(), title: place(&all[0].workspace), rows, edit, ..Default::default() })
        }
        "start_now" => {
            wrong(&|x| x.lined(), "is not in the queue.")?;
            just(act(all.iter().map(|x| at(x, "Starts now")).collect()))
        }
        "unqueue" => {
            wrong(&|x| x.lined(), "is not in the queue.")?;
            ask(act(all.iter().map(|x| at(x, "Deleted before it started")).collect()))
        }
        "stop" => {
            wrong(&|x| x.active() && !x.lined(), "is not at work.")?;
            ask(act(all.iter().map(|x| at(x, "Stopped")).collect()))
        }
        "try_again" => {
            wrong(&|x| x.status == Status::Error, "did not fail.")?;
            ask(act(all.iter().map(|x| at(x, "Goes on")).collect()))
        }
        "archive" | "bring_back" => {
            let on = op == "archive";
            wrong(&|x| !x.active(), "is still at work.")?;
            let some: Vec<&Run> = all.iter().filter(|x| x.archived != on).collect();
            if some.is_empty() {
                return Ok(Answer::Text("They already are.".into()));
            }
            let rows = some.iter().map(|x| at(x, if on { "Archived" } else { "Back on the list" })).collect();
            just(Change { area: "task".into(), op: op.into(), rows, edit: Edit::Archive { ids: some.iter().map(|x| x.id.clone()).collect(), on }, ..Default::default() })
        }
        "delete" => {
            wrong(&|x| !x.active(), "is still at work. Stop it first.")?;
            let gone = |x: &Run| if x.worktree.is_some() && x.pr.is_none() { "Deleted, with its changes" } else { "Deleted" };
            ask(act(all.iter().map(|x| at(x, gone(x))).collect()))
        }
        _ => Err("op is list, add, order, start_now, unqueue, stop, try_again, archive, bring_back or delete.".into()),
    }
}

/// What can't be taken back. Gives which of `ids` it worked for, and what went wrong with the others.
pub async fn act(e: &Arc<Engine>, op: &str, ids: &[String], args: &Value) -> Result<(Vec<usize>, Vec<String>), String> {
    let first = ids.first().ok_or("Say which.")?;
    if op == "set_up" {
        crate::howto::begin(e, first, false).await?;
        return Ok((vec![0], vec![]));
    }
    let (mut done, mut not) = (vec![], vec![]);
    let mut note = |i: usize, name: &str, came: Result<(), String>| match came {
        Ok(()) => done.push(i),
        Err(why) => not.push(format!("\u{201c}{name}\u{201d}: {why}")),
    };
    if op == "add" {
        let new: Vec<New> = serde_json::from_value(args["tasks"].clone()).map_err(|_| "Give tasks, each with a prompt.")?;
        for (i, t) in new.into_iter().enumerate() {
            let code = t.mode != "ask";
            let may = if code { may_do(e, first).1 } else { StartRequest { can_edit: Some(false), ..Default::default() } };
            let name = truncate(if t.title.trim().is_empty() { t.prompt.trim() } else { t.title.trim() }, 60);
            let q = StartRequest {
                prompt: t.prompt.trim().into(), title: t.title.trim().into(), mode: if code { "code" } else { "ask" }.into(), workspace: first.clone(),
                queue: true, flow: crate::workflow::USUAL.into(), ..may
            };
            note(i, &name, e.start(q).await.map(drop));
        }
    } else {
        for (i, id) in ids.iter().enumerate() {
            let name = e.get_run(id).map_or(id.clone(), |r| r.title);
            let came = match op {
                "start_now" => line::start_now(e, id),
                "unqueue" => line::remove(e, id).await,
                "stop" => {
                    e.stop(id);
                    Ok(())
                }
                "try_again" => e.try_again(id, None).await,
                "delete" => e.delete(id).await,
                _ => Err("There is no such thing to do.".into()),
            };
            note(i, &name, came);
        }
    }
    if done.is_empty() { Err(not.join(" ")) } else { Ok((done, not)) }
}

// ---- connections ------------------------------------------------------------

/// A service people can add in one step, from the list the window uses too.
#[derive(Deserialize)]
struct Known {
    id: String,
    name: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    token: Value,
}

static KNOWN: LazyLock<Vec<Known>> = LazyLock::new(|| serde_json::from_str(include_str!("../../src/lib/services.json")).expect("the list of services"));

pub(crate) fn connections(e: &Engine, args: &Value) -> Result<Answer, String> {
    let op = args["op"].as_str().unwrap_or("list");
    let state = e.mcp.list();
    let of = |id: &str| state.as_array().into_iter().flatten().find(|s| s["id"] == id);
    let all = e.mcp.servers();
    if op == "list" {
        let s = e.secrets();
        let own = [("Slack", &s.slack_token), ("Linear", &s.linear_api_key), ("Jira", &s.jira.token), ("GitLab", &s.gitlab.token), ("Sentry", &s.sentry.token), ("Calendar", &s.calendar_url)];
        let mut out = vec!["What Tota reads by itself. The user connects these in Integrations:".to_string()];
        out.extend(own.iter().map(|(name, key)| format!("- {name}: {}", if key.is_empty() { "not connected" } else { "connected" })));
        out.push("Tools that tasks can use:".into());
        out.extend(all.iter().map(|x| format!("- {} [{}]{}", x.name, how(x, of(&x.id)), if x.url.is_empty() { " a program on this computer".into() } else { format!(" {}", x.url) })));
        let left: Vec<&str> = KNOWN.iter().filter(|k| !k.url.is_empty() && k.token.is_null() && !all.iter().any(|x| x.preset == k.id)).map(|k| k.name.as_str()).collect();
        out.push(format!("Can be added by name: {}.", left.join(", ")));
        return Ok(Answer::Text(out.join("\n")));
    }
    let name = text(args, "name").filter(|n| !n.is_empty()).ok_or("Say which connection, by its name.")?;
    let now = all.iter().find(|x| x.name.eq_ignore_ascii_case(&name)).cloned();
    if op == "add" {
        if let Some(x) = now {
            return Ok(Answer::Text(format!("{} is already there. It is {}.", x.name, how(&x, of(&x.id)))));
        }
        let url = text(args, "url").unwrap_or_default();
        let known = KNOWN.iter().find(|k| k.name.eq_ignore_ascii_case(&name) && (url.is_empty() || url == k.url));
        let server = match known {
            Some(k) if !k.token.is_null() || k.url.is_empty() => return Err(format!("{} needs a key, which only the user can give: in Integrations.", k.name)),
            Some(k) => Server { name: k.name.clone(), preset: k.id.clone(), url: k.url.clone(), enabled: true, ..Default::default() },
            None if url.is_empty() => return Err("Tota doesn't know that service. Give the https address of its MCP server. A program on this computer is added by the user, in Integrations.".into()),
            None => Server { name: truncate(&name, 60), url, enabled: true, ..Default::default() },
        };
        crate::mcp::check(&server)?;
        // Those are where keys end up, and they would be in the conversation.
        if reqwest::Url::parse(&server.url).is_ok_and(|u| !u.username().is_empty() || u.password().is_some() || u.query().is_some() || u.fragment().is_some()) {
            return Err("That address has more in it than where the server is, which may be a key. The user adds it in Integrations.".into());
        }
        let rows = vec![row("Address", "", &server.url), row("Used by", "", "Every task")];
        return ask(Change { area: "connection".into(), op: "add".into(), title: server.name.clone(), rows, edit: Edit::Connection { before: None, after: Some(server) }, ..Default::default() });
    }
    let x = now.ok_or("There is no such connection. Look it up with op list. What Tota reads by itself is changed by the user, in Integrations.")?;
    let what = || row(if x.url.is_empty() { "Program" } else { "Address" }, "", if x.url.is_empty() { &x.command } else { &x.url });
    match op {
        "on" | "off" => {
            let on = op == "on";
            if x.enabled == on {
                return Ok(Answer::Text(format!("{} is already switched {op}. It is {}.", x.name, how(&x, of(&x.id)))));
            }
            let mut rows = vec![row("Tasks can use it", if on { "No" } else { "Yes" }, if on { "Yes" } else { "No" })];
            if on { rows.push(what()) }
            let change = Change { area: "connection".into(), op: "edit".into(), title: x.name.clone(), rows, edit: Edit::Connection { after: Some(Server { enabled: on, ..x.clone() }), before: Some(x) }, ..Default::default() };
            if on { ask(change) } else { just(change) }
        }
        "remove" => {
            let rows = vec![what(), row("Sign-in", "", "Forgotten, also if you undo this")];
            ask(Change { area: "connection".into(), op: "remove".into(), title: x.name.clone(), rows, edit: Edit::Connection { before: Some(x), after: None }, ..Default::default() })
        }
        _ => Err("op is list, add, on, off or remove.".into()),
    }
}

/// How a connection is. Never in the words of the other side.
fn how(x: &Server, state: Option<&Value>) -> String {
    let status = state.map_or("", |s| s["status"].as_str().unwrap_or(""));
    match status {
        _ if !x.enabled => "off".into(),
        "connected" => format!("connected, {} tools", state.map_or(0, |s| s["tools"].as_array().map_or(0, Vec::len))),
        "signin" => "waiting for the user to sign in".into(),
        "connecting" => "connecting".into(),
        "error" => "on, but it could not connect. The user sees why in Integrations".into(),
        _ => "on".into(),
    }
}

/// Put a connection as `to` says, if it is still as `from` says. Gives it with its id.
pub async fn connect(e: &Engine, from: Option<&Server>, to: Option<&Server>) -> Result<Option<Server>, String> {
    let now = from.and_then(|f| e.mcp.servers().into_iter().find(|s| s.id == f.id));
    if now.as_ref() != from {
        return Err(MOVED.into());
    }
    let Some(to) = to else {
        if let Some(f) = from { e.mcp.remove(&f.id).await? }
        return Ok(None);
    };
    let id = from.map(|f| f.id.clone()).unwrap_or_default();
    let saved = e.mcp.save(Server { id, ..to.clone() }, None).await?;
    if saved.enabled {
        // How it went is in its state.
        let _ = e.mcp.connect(&saved.id).await;
    }
    Ok(Some(saved))
}

/// What the agent hears of it.
pub fn came(e: &Engine, s: &Server) -> String {
    let state = e.mcp.list();
    let how = how(s, state.as_array().into_iter().flatten().find(|x| x["id"] == s.id.as_str()));
    let next = if how.starts_with("waiting") { " There is a Sign in button on the card in this conversation." } else if s.enabled { " Tasks that start from now on can use it, and this one from the user's next message." } else { "" };
    format!(" It is {how}.{next}")
}

/// The words for the log, and for the agent.
pub fn words(c: &Change) -> String {
    let names = || c.rows.iter().map(|r| format!("\u{201c}{}\u{201d}", r.name)).collect::<Vec<_>>().join(", ");
    match (c.area.as_str(), c.op.as_str()) {
        ("project", "add") => format!("Added the project {}.", c.title),
        ("project", "remove") => format!("Took the project {} off the list.", c.title),
        ("project", _) => format!("A task finds out how {} runs.", c.title),
        ("connection", "add") => format!("Added the connection {}.", c.title),
        ("connection", "remove") => format!("Removed the connection {}.", c.title),
        ("connection", _) => format!("Switched the connection {} {}.", c.title, if c.rows.first().is_some_and(|r| r.to == "Yes") { "on" } else { "off" }),
        (_, "add") => format!("Added to the queue of {}: {}.", c.title, names()),
        (_, "order") => format!("Put the queue of {} in this order: {}.", c.title, names()),
        (_, "start_now") => format!("Starts now: {}.", names()),
        (_, "unqueue") => format!("Taken out of the queue and deleted: {}.", names()),
        (_, "stop") => format!("Stopped: {}.", names()),
        (_, "try_again") => format!("Goes on: {}.", names()),
        (_, "archive") => format!("Archived: {}.", names()),
        (_, "bring_back") => format!("Back on the list: {}.", names()),
        _ => format!("Deleted: {}.", names()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_services_are_ones_that_can_be_added() {
        assert!(KNOWN.len() > 10);
        for k in KNOWN.iter().filter(|k| !k.url.is_empty()) {
            crate::mcp::check(&Server { name: k.name.clone(), url: k.url.clone(), ..Default::default() }).unwrap();
        }
        assert!(json!(KNOWN.iter().map(|k| &k.id).collect::<Vec<_>>()).to_string().contains("linear"));
    }
}
