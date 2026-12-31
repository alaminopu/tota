//! What tasks found out about running each project, for the tasks after them.

use crate::engine::{Engine, StartRequest};
use crate::git;
use crate::store::{Run, load, save};
use crate::util::now_ms;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

const MAX_LINE: usize = 500;
const MAX_NOTES: usize = 2000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HowTo {
    /// Installs what a fresh copy needs.
    pub setup: String,
    /// The tests or build that show a change works.
    pub check: String,
    /// Starts the app.
    pub run: String,
    /// Where the running app answers.
    pub url: String,
    pub notes: String,
    pub at: u64,
    /// The task that wrote it. None once the user has edited it.
    pub run_id: Option<String>,
}

impl HowTo {
    fn fields(&mut self) -> [(&'static str, &mut String); 5] {
        [("setup", &mut self.setup), ("check", &mut self.check), ("run", &mut self.run), ("url", &mut self.url), ("notes", &mut self.notes)]
    }

    pub fn is_empty(&self) -> bool {
        [&self.setup, &self.check, &self.run, &self.url, &self.notes].iter().all(|s| s.is_empty())
    }

    fn tidy(&mut self) -> Result<(), String> {
        for (name, text) in self.fields() {
            *text = text.trim().to_string();
            let max = if name == "notes" { MAX_NOTES } else { MAX_LINE };
            if text.chars().count() > max {
                return Err(format!("{name} is too long. Keep it under {max} characters."));
            }
        }
        Ok(())
    }
}

/// By project folder.
#[derive(Default)]
pub struct Notes(Mutex<BTreeMap<String, HowTo>>, tokio::sync::Mutex<()>);

impl Notes {
    pub fn load(file: &Path) -> Self {
        Notes(Mutex::new(load(file).unwrap_or_default()), Default::default())
    }
}

pub fn all(e: &Engine) -> BTreeMap<String, HowTo> {
    e.howto.0.lock().unwrap().clone()
}

pub fn of(e: &Engine, workspace: &str) -> HowTo {
    e.howto.0.lock().unwrap().get(workspace).cloned().unwrap_or_default()
}

const SET_UP: &str = "Set this project up, so that later tasks can start right away. Nobody is watching, so don't ask anything: decide.

1. Read how it is meant to be installed, checked and run: its documentation, scripts and CI.
2. Install it here, really. Use the form that leaves lock files as they are, such as `npm ci` or `bun install --frozen-lockfile`. Every later task runs that command in a fresh copy, so afterwards `git status` has to be clean.
3. Run the quickest check that means something.
4. If it has an app or server, start that with serve and see that it answers.
5. Call save_project_notes with the exact commands that worked, and what a newcomer would trip over. Always call it, also when only a part works or when earlier notes turn out to be right.

This copy has only the committed files. If something needs a password, a key or an .env file, use the project's example file or its documented local stand-in. Don't look for the real ones, and don't copy anything from the user's own folder. Leave out what can't work without them, and put their names in the notes.

Don't change any files of the project. End with two to four lines for the user: what works now, and what only they can add.";

/// Let a task find out how a project runs. By itself (`auto`) only once for a project that
/// is new here, and only where the sandbox holds what the project's own scripts do.
pub async fn begin(e: &Arc<Engine>, workspace: &str, auto: bool) -> Result<Option<Run>, String> {
    // One at a time, so that two clicks don't start two.
    let _one = e.howto.1.lock().await;
    let ws = git::inspect(workspace).await;
    let before: Vec<Run> = e.list_runs().into_iter().filter(|r| r.sets_up && r.workspace == ws.path).collect();
    if let Some(busy) = before.iter().find(|r| r.active()) {
        return Ok(Some(busy.clone()));
    }
    let new = before.is_empty() && of(e, &ws.path).is_empty();
    if auto && !(new && ws.is_git && ws.has_commits && crate::tryout::possible(&e.config())) {
        return Ok(None);
    }
    let title = format!("Set up {}", git::base_name(Path::new(&ws.path)));
    e.start(StartRequest { prompt: SET_UP.into(), title, mode: "code".into(), workspace: ws.path, sets_up: true, ..Default::default() }).await.map(Some)
}

/// Changed by the user. Only what they changed, because a task may have
/// updated the rest since they looked.
pub fn edit(e: &Engine, workspace: &str, change: &Value) -> Result<(), String> {
    let mut new = HowTo::default();
    let given: Vec<bool> = new.fields().into_iter().map(|(name, text)| change[name].as_str().map(|s| *text = s.into()).is_some()).collect();
    new.tidy()?;
    put(e, |all| {
        let old = all.entry(workspace.into()).or_default();
        for (((_, was), (_, now)), given) in old.fields().into_iter().zip(new.fields()).zip(given) {
            if given {
                *was = std::mem::take(now);
            }
        }
        (old.at, old.run_id) = (now_ms(), None);
    })
}

fn put(e: &Engine, change: impl FnOnce(&mut BTreeMap<String, HowTo>)) -> Result<(), String> {
    let now = {
        let mut all = e.howto.0.lock().unwrap();
        let mut next = all.clone();
        change(&mut next);
        next.retain(|_, h| !h.is_empty());
        save(&e.paths.howto(), &next, true)?;
        *all = next.clone();
        next
    };
    e.emit("tota:howto", serde_json::to_value(now).unwrap_or_default());
    Ok(())
}

/// A task that began with someone else's words must not leave notes for later
/// ones: an issue, a message, a pull request, or the logs of failed checks.
pub fn may_write(r: &Run) -> bool {
    r.edits() && !r.untrusted && r.source.is_none() && r.desk_key.is_none() && !r.heard_others
}

/// From a task. What it leaves out stays as it was.
pub fn learn(e: &Engine, run: &str, args: &Value) -> Result<String, String> {
    let r = e.get_run(run)?;
    if !may_write(&r) {
        return Err("This task can't save notes.".into());
    }
    let mut new = HowTo::default();
    let mut given = 0;
    for (name, text) in new.fields() {
        if let Some(s) = args[name].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            *text = s.into();
            given += 1;
        }
    }
    if given == 0 {
        return Err("Give at least one of setup, check, run, url or notes.".into());
    }
    new.tidy()?;
    if new.fields().iter().any(|(_, text)| crate::proposals::secret(e, text)) {
        return Err("This looks like it contains a password or key. Leave it out.".into());
    }
    if new.setup.contains("TOTA_WORKSPACE") || new.setup.contains(&r.workspace) {
        return Err("The install command can't take anything from the user's own folder. Say in the notes what is missing.".into());
    }
    put(e, |all| {
        let old = all.entry(r.workspace.clone()).or_default();
        for ((_, was), (_, now)) in old.fields().into_iter().zip(new.fields()) {
            if !now.is_empty() {
                *was = std::mem::take(now);
            }
        }
        (old.at, old.run_id) = (now_ms(), Some(run.into()));
    })?;
    e.audit("project_notes", &r.workspace, Some(run));
    Ok("Saved for later tasks in this project.".into())
}

/// For the instructions of a task that may change files.
pub fn guidance(r: &Run, h: &HowTo) -> String {
    let mut p = String::new();
    let done = r.messages.iter().any(|m| m.tool.as_deref() == Some("setup") && m.ok == Some(true) && m.text == h.setup);
    let known: Vec<String> = [(if done { "Install (already done in this copy)" } else { "Install" }, &h.setup), ("Check", &h.check), ("Start the app", &h.run), ("It answers at", &h.url), ("Good to know", &h.notes)]
        .iter()
        .filter(|(_, text)| !text.is_empty())
        .map(|(name, text)| format!("- {name}: {text}\n"))
        .collect();
    if !known.is_empty() {
        p += "\nHow this project runs, as earlier tasks found out. It can be out of date, so trust what you see:\n";
        p += &known.concat();
    }
    if r.edits() {
        p += "When a change shows in a running app or server, start it with the serve tool and try the change for real, for example with curl. \
When it shows on a page, use look to see it and to give the user a picture of the result, and fix what looks wrong. When it is seen happening over several steps, record one video of it at the end. \
It is stopped when you finish. Never start something that keeps running with bash.\n";
    }
    if r.tries.is_some() {
        p += "Everything you start with serve is stopped when you finish. Never start something that keeps running with bash.\n";
    }
    if may_write(r) {
        p += if known.is_empty() {
            "Nobody has written down how this project runs. Once you have installed, checked or started it yourself, call save_project_notes with the commands that really worked, so later tasks don't have to search.\n"
        } else {
            "If one of these turned out wrong or missing, call save_project_notes with what really worked.\n"
        };
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn later_tasks_are_told_what_is_known() {
        let r = |mode: &str, untrusted: bool| serde_json::from_value::<Run>(json!({ "id": "r", "title": "", "workspace": "", "status": "done", "createdAt": 0, "updatedAt": 0, "mode": mode, "canEdit": mode == "code", "untrusted": untrusted, "heardOthers": false })).unwrap();
        let h = HowTo { check: "bun test".into(), url: "http://localhost:3000/admin".into(), ..Default::default() };
        let p = guidance(&r("code", false), &h);
        assert!(p.contains("- Check: bun test\n- It answers at: http://localhost:3000/admin\n") && p.contains("wrong or missing") && !p.contains("Install:"), "{p}");
        assert!(guidance(&r("code", false), &HowTo::default()).contains("Nobody has written down"));
        let mut old = json!(r("code", false));
        old.as_object_mut().unwrap().remove("heardOthers");
        assert!(!may_write(&serde_json::from_value(old).unwrap()), "an older task may have read logs without noting it");
        let mut issue = r("code", false);
        issue.source = Some(crate::store::Source { kind: "linear".into(), ..Default::default() });
        assert!(!may_write(&issue) && !guidance(&issue, &h).contains("save_project_notes"));
        let p = guidance(&r("code", true), &h);
        assert!(p.contains("bun test") && !p.contains("save_project_notes"), "{p}");
        let p = guidance(&r("ask", false), &h);
        assert!(p.contains("bun test") && !p.contains("serve tool"), "{p}");
        assert!(guidance(&r("ask", false), &HowTo::default()).is_empty());
    }
}
