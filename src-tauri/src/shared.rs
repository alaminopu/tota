//! Workflows that a team keeps in its project, in `.tota/workflows.json`.
//!
//! What is in one steers an agent, and other people wrote it. So a task only gets one the user has looked at and said
//! yes to, word for word as it was then. That yes is kept here, out of reach of the project, its branches and the tools
//! agents have for settings. Whatever happens to the file, the version agreed to stays until the user says otherwise.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::future::Future;
use std::sync::{Arc, Mutex};

use crate::engine::Engine;
use crate::store::{load, save};
use crate::workflow::{self, Workflow};

pub const FILE: &str = ".tota/workflows.json";
const MAX_BYTES: usize = 200_000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Shared {
    /// On the main branch, as far as the file could last be read.
    pub there: Vec<Workflow>,
    /// What the user said yes to. Only these are used.
    pub agreed: Vec<Workflow>,
    /// What they said no to, so that it isn't asked again. None: that it is gone.
    pub no: BTreeMap<String, Option<Workflow>>,
    /// Why the file can't be read.
    pub wrong: String,
}

impl Shared {
    fn now(&self, id: &str) -> Option<&Workflow> {
        self.there.iter().find(|w| w.id == id)
    }

    fn found(&mut self, read: Result<Vec<Workflow>, String>) {
        match read {
            Ok(there) => (self.there, self.wrong) = (there, String::new()),
            Err(why) => self.wrong = why,
        }
        // A no is for what was there, like a yes.
        let no = std::mem::take(&mut self.no);
        self.no = no.into_iter().filter(|(id, w)| self.now(id) == w.as_ref()).collect();
    }

    fn answer(&mut self, id: &str, shown: Option<Workflow>, yes: bool) -> Result<(), String> {
        // No to the one in use, whether or not that is what is there now. Then they don't want what replaced it either, until they say so.
        if !yes && shown.is_some() && self.agreed.iter().any(|w| Some(w) == shown.as_ref()) {
            self.agreed.retain(|w| w.id != id);
            self.no.remove(id);
            if let Some(now) = self.now(id).cloned() {
                self.no.insert(id.into(), Some(now));
            }
            return Ok(());
        }
        if self.now(id) != shown.as_ref() || (shown.is_none() && !self.agreed.iter().any(|w| w.id == id)) {
            return Err("This changed since you looked at it. Look again.".into());
        }
        self.no.remove(id);
        if !yes {
            // Of an older version they agreed to, this says nothing.
            self.no.insert(id.into(), shown);
            return Ok(());
        }
        let at = self.agreed.iter().position(|w| w.id == id);
        match (at, shown) {
            (Some(i), Some(w)) => self.agreed[i] = w,
            (Some(i), None) => drop(self.agreed.remove(i)),
            (None, w) => self.agreed.extend(w),
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Kept {
    /// By project folder.
    all: Mutex<BTreeMap<String, Shared>>,
    /// One look at a project at a time, so that what an earlier one read can't replace what a later one did.
    looks: Mutex<BTreeMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

impl Kept {
    pub fn load(file: &Path) -> Self {
        Kept { all: Mutex::new(load(file).unwrap_or_default()), ..Default::default() }
    }
}

pub fn all(e: &Engine) -> BTreeMap<String, Shared> {
    e.shared.all.lock().unwrap().clone()
}

/// The ones tasks in this project can go through.
pub fn agreed(e: &Engine, workspace: &str) -> Vec<Workflow> {
    e.shared.all.lock().unwrap().get(workspace).map(|s| s.agreed.clone()).unwrap_or_default()
}

fn change(e: &Engine, workspace: &str, f: impl FnOnce(&mut Shared) -> Result<(), String>) -> Result<(), String> {
    let mut all = e.shared.all.lock().unwrap();
    let mut next = all.clone();
    f(next.entry(workspace.into()).or_default())?;
    next.retain(|_, s| *s != Shared::default());
    if *all == next {
        return Ok(());
    }
    save(&e.paths.shared(), &next, true)?;
    *all = next;
    // Before anyone else can change it, so the window hears of each change in order and ends with the last.
    e.emit("tota:shared", serde_json::to_value(&*all).unwrap_or_default());
    Ok(())
}

/// See what the project shares now.
pub async fn look(e: &Engine, workspace: &str) {
    let turn = turn(e, workspace);
    let _turn = turn.lock().await;
    take(e, workspace, on_main(workspace)).await;
}

fn turn(e: &Engine, workspace: &str) -> Arc<tokio::sync::Mutex<()>> {
    e.shared.looks.lock().unwrap().entry(workspace.into()).or_default().clone()
}

async fn on_main(workspace: &str) -> Result<Vec<Workflow>, String> {
    let text = crate::git::on_main(Path::new(workspace), FILE, MAX_BYTES).await;
    text.and_then(|t| t.map_or(Ok(vec![]), |t| workflow::read(&t)))
}

/// Only in a turn that began before the reading did.
async fn take(e: &Engine, workspace: &str, read: impl Future<Output = Result<Vec<Workflow>, String>>) {
    let read = read.await;
    if let Err(why) = change(e, workspace, |s| {
        s.found(read);
        Ok(())
    }) {
        eprintln!("tota: {why}");
    }
}

/// Each on its own, because a project on a drive that doesn't answer holds up its own look, and nothing else.
pub fn look_all(e: Arc<Engine>) {
    for w in e.config().recent_workspaces {
        let e = e.clone();
        tokio::spawn(async move {
            let turn = turn(&e, &w);
            // One that still waits for the last look gets no second one on top.
            let Ok(_turn) = turn.try_lock() else { return };
            // A folder that is away for now, such as on a drive, has nothing wrong with its file.
            if tokio::fs::try_exists(Path::new(&w).join(".git")).await.unwrap_or(false) {
                take(&e, &w, on_main(&w)).await;
            }
        });
    }
}

/// The user's word, for exactly what they were shown. Only the window calls this.
pub fn answer(e: &Engine, workspace: &str, id: &str, shown: Option<Workflow>, yes: bool) -> Result<(), String> {
    let name = |s: &Shared| s.now(id).or(s.agreed.iter().find(|w| w.id == id)).map_or(String::new(), |w| w.name.clone());
    let gone = shown.is_none();
    let (mut called, mut stops) = (String::new(), false);
    change(e, workspace, |s| {
        called = name(s);
        stops = !yes && !gone && s.agreed.iter().any(|w| Some(w) == shown.as_ref());
        s.answer(id, shown, yes)
    })?;
    let what = match (yes, gone) {
        (true, false) => "Agreed to",
        _ if stops => "Stopped using",
        (false, false) => "Said no to",
        (true, true) => "Stopped using",
        (false, true) => "Kept",
    };
    e.audit("setting", &format!("{what} the workflow \u{201c}{called}\u{201d} that {} shares.", crate::git::base_name(Path::new(workspace))), None);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(notes: &str) -> Workflow {
        Workflow { id: "project:a".into(), notes: notes.into(), ..Default::default() }
    }

    #[test]
    fn a_yes_holds_for_exactly_one_content() {
        let mut s = Shared::default();
        s.found(Ok(vec![w("one")]));
        assert!(s.agreed.is_empty(), "nothing is used before");
        assert!(s.answer("project:a", Some(w("two")), true).is_err() && s.answer("project:b", None, true).is_err() && s.answer("project:a", None, true).is_err());
        s.answer("project:a", Some(w("one")), true).unwrap();
        // Any difference is another content, and the old one stays in use.
        let mut models = w("one");
        models.reviews[0].model = "a/b".into();
        for other in [w("one."), models, Workflow { rounds: 1, ..w("one") }, Workflow { test: false, ..w("one") }, Workflow { name: "B".into(), ..w("one") }] {
            s.found(Ok(vec![other.clone()]));
            assert_eq!((&s.agreed, s.now("project:a")), (&vec![w("one")], Some(&other)));
            assert!(s.answer("project:a", Some(w("one")), true).is_err(), "it is not what is there now");
        }
        s.found(Ok(vec![w("two")]));
        s.answer("project:a", Some(w("two")), true).unwrap();
        assert_eq!(s.agreed, [w("two")]);
    }

    #[test]
    fn a_no_is_remembered_until_there_is_something_else() {
        let mut s = Shared { agreed: vec![w("one")], ..Default::default() };
        s.found(Ok(vec![w("two")]));
        s.answer("project:a", Some(w("two")), false).unwrap();
        s.found(Ok(vec![w("two")]));
        assert_eq!((&s.agreed, s.no.len()), (&vec![w("one")], 1));
        // Gone is a change as well: it stays in use until the user agrees to that.
        s.found(Ok(vec![]));
        assert!(s.no.is_empty() && s.agreed == [w("one")]);
        s.answer("project:a", None, false).unwrap();
        assert_eq!((s.agreed.len(), &s.no["project:a"]), (1, &None));
        s.answer("project:a", None, true).unwrap();
        assert!(s.agreed.is_empty() && s.no.is_empty());
        // A yes can be taken back.
        s.found(Ok(vec![w("one")]));
        s.answer("project:a", Some(w("one")), true).unwrap();
        s.answer("project:a", Some(w("one")), false).unwrap();
        assert!(s.agreed.is_empty() && s.no.len() == 1);
        // Also of an older version, whether the new one still waits, was refused or is gone. Nobody has to agree to that first.
        for (there, refused) in [(vec![w("two")], false), (vec![w("two")], true), (vec![], false), (vec![], true)] {
            let mut s = Shared { agreed: vec![w("one")], ..Default::default() };
            s.found(Ok(there.clone()));
            if refused {
                s.answer("project:a", there.first().cloned(), false).unwrap();
            }
            s.answer("project:a", Some(w("one")), false).unwrap();
            assert_eq!((s.agreed.len(), s.no.values().flatten().cloned().collect::<Vec<_>>()), (0, there.clone()));
            assert_eq!(s.no.len(), there.len(), "nothing is left of one that is gone");
            assert!(s.answer("project:a", Some(w("one")), true).is_err(), "it can't come back without being there");
        }
    }

    #[test]
    fn a_file_that_cant_be_read_changes_nothing_but_says_why() {
        let mut s = Shared { there: vec![w("two")], agreed: vec![w("one")], ..Default::default() };
        s.found(Err("It is larger than 200 KB.".into()));
        assert_eq!((s.there.len(), s.agreed.len(), s.wrong.as_str()), (1, 1, "It is larger than 200 KB."));
        s.found(Ok(vec![w("two")]));
        assert!(s.wrong.is_empty());
    }

    use std::time::Duration;

    fn engine(name: &str, emit: crate::engine::Emit) -> Arc<Engine> {
        let home = std::env::temp_dir().join(format!("tota-shared-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        Engine::new(home, emit)
    }

    #[test]
    fn the_window_ends_with_the_last_change() {
        let heard = Arc::new(Mutex::new(vec![]));
        let (h, first) = (heard.clone(), std::sync::atomic::AtomicBool::new(true));
        // The first message is slow to leave.
        let e = engine("order", Arc::new(move |_, v| {
            if first.swap(false, std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(300));
            }
            h.lock().unwrap().push(v);
        }));
        std::thread::scope(|s| {
            s.spawn(|| change(&e, "/p", |s| {
                s.found(Ok(vec![w("one")]));
                Ok(())
            })
            .unwrap());
            std::thread::sleep(Duration::from_millis(100));
            s.spawn(|| answer(&e, "/p", "project:a", Some(w("one")), true).unwrap());
        });
        let heard: Vec<_> = heard.lock().unwrap().iter().filter(|v| v.get("/p").is_some()).cloned().collect();
        assert_eq!((heard.len(), heard.last()), (2, Some(&serde_json::to_value(all(&e)).unwrap())));
        let _ = std::fs::remove_dir_all(&e.paths.home);
    }

    #[tokio::test]
    async fn a_look_waits_for_the_one_before_it() {
        let e = engine("turns", Arc::new(|_, _| {}));
        // One that began earlier and is slow.
        let earlier = async {
            let turn = turn(&e, "/p");
            let _turn = turn.lock().await;
            let read = async {
                tokio::time::sleep(Duration::from_millis(200)).await;
                Ok(vec![w("old")])
            };
            take(&e, "/p", read).await;
        };
        let later = async {
            tokio::time::sleep(Duration::from_millis(50)).await;
            look(&e, "/p").await;
            // "/p" is no repository, which is what the later one found.
            all(&e)["/p"].wrong.clone()
        };
        let (_, wrong) = tokio::join!(earlier, later);
        let s = all(&e).remove("/p").unwrap();
        assert!(!wrong.is_empty() && s.wrong == wrong && s.there == [w("old")], "{s:?}");
        // Another project doesn't wait for it.
        let turn = turn(&e, "/p");
        let _stuck = turn.lock().await;
        tokio::time::timeout(Duration::from_secs(20), look(&e, "/q")).await.unwrap();
        let _ = std::fs::remove_dir_all(&e.paths.home);
    }
}
