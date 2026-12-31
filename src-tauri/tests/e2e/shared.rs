//! Workflows a team keeps in its project: what checks a task is what the user agreed to, whatever happens to the file.

use super::flow::{fine, flow, marks, plan, reviews, state, write};
use super::proposals::tools;
use super::*;
use tota_lib::flow::State;
use tota_lib::shared::{self, FILE, Shared};
use tota_lib::workflow::Workflow;

const TEAM: &str = "project:team";

fn file(notes: &str, model: &str) -> String {
    json!([{ "id": "team", "name": "Team", "notes": notes, "test": false, "reviews": [{ "id": "security", "name": "Security", "notes": "Look for leaks.", "model": model }], "rounds": 1 }]).to_string()
}

/// Someone else puts this in the file, and it is merged.
fn merge(t: &T, text: &str) {
    let theirs = t.repo.with_file_name("theirs");
    if !theirs.exists() {
        sh(&t.repo, "git clone -q --bare . ../origin.git && git remote add origin ../origin.git && git fetch -q");
        sh(theirs.parent().unwrap(), "git clone -q origin.git theirs && cd theirs && git config user.email o@o && git config user.name o && mkdir .tota");
    }
    std::fs::write(theirs.join(FILE), text).unwrap();
    sh(&theirs, "git add -A && git commit -qm 'Change the workflows' && git push -q origin main");
}

async fn now(t: &T) -> Shared {
    let here = t.place().await;
    shared::look(&t.engine, &here).await;
    shared::all(&t.engine).remove(&here).unwrap_or_default()
}

async fn agree(t: &T, w: &Workflow) -> Result<(), String> {
    shared::answer(&t.engine, &t.place().await, &w.id, Some(w.clone()), true)
}

fn by(r: &Run) -> &Workflow {
    &r.flow.as_ref().unwrap().by
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_cannot_change_what_checks_it() {
    let Some(t) = setup("shared-own") else { return };
    merge(&t, &file("Be kind.", ""));
    sh(&t.repo, "git fetch -q && git merge -q origin/main");
    let start = async |name: &str, work: Value, looks: Value| t.start_with(&flow(name, work, looks), "code", |r| r.flow = TEAM.into()).await;

    // Before the user has said yes, it is not there for a task, and that is no reason to check less.
    let s = now(&t).await;
    assert!(s.agreed.is_empty() && s.there.len() == 1 && s.wrong.is_empty(), "{s:?}");
    let id = start("shared-early", json!([[plan(), write("a.txt", "good\n")]]), json!([fine()])).await;
    let r = t.done(&id).await;
    assert_eq!((by(&r).id.as_str(), reviews("shared-early")), ("feature", 1));

    agree(&t, &s.there[0]).await.unwrap();
    // The task takes every check out of the file, in its own branch.
    let work = json!([[plan(), write(FILE, "[]"), write("a.txt", "good\n")]]);
    let id = start("shared-own", work, json!([fine()])).await;
    let r = t.done(&id).await;
    assert_eq!((by(&r).id.as_str(), by(&r).notes.as_str(), reviews("shared-own"), state(&r, "security")), (TEAM, "Be kind.", 1, State::Done), "{r:#?}");
    let wt = PathBuf::from(r.worktree.clone().unwrap());
    assert_eq!(std::fs::read_to_string(wt.join(FILE)).unwrap(), "[]");

    // Nor does it change anything for others: in its branch, in the user's folder, or in a commit that is not on the remote.
    sh(&wt, "git add -A && git commit -qm out");
    let same = async |what: &str| {
        let s = now(&t).await;
        assert!(s.there == s.agreed && s.agreed.len() == 1 && s.agreed[0].reviews.len() == 1, "{what}: {s:?}");
    };
    same("its branch").await;
    std::fs::write(t.repo.join(FILE), "[]").unwrap();
    same("the folder").await;
    sh(&t.repo, "git add -A && git commit -qm out");
    same("a commit here").await;
    let id = start("shared-next", json!([[plan(), write("b.txt", "good\n")]]), json!([fine()])).await;
    let r = t.done(&id).await;
    assert_eq!((reviews("shared-next"), state(&r, "security")), (1, State::Done));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_on_main_asks_again() {
    let Some(t) = setup("shared-again") else { return };
    merge(&t, &file("Old.", ""));
    sh(&t.repo, "git fetch -q");
    let old = now(&t).await.there[0].clone();
    agree(&t, &old).await.unwrap();
    let mut c = t.engine.config();
    c.workspaces.entry(t.place().await).or_default().workflow = TEAM.into();
    t.engine.save_config(c).unwrap();
    let notes = async |name: &str| {
        let work = flow(name, json!([[plan(), write("a.txt", name)]]), json!([fine()]));
        let id = t.start_with(&work, "code", |r| r.flow = "usual".into()).await;
        by(&t.done(&id).await).notes.clone()
    };
    assert_eq!(notes("shared-1").await, "Old.");

    // Merged there, but not fetched here.
    merge(&t, &file("New.", ""));
    assert_eq!(now(&t).await.there, std::slice::from_ref(&old));
    sh(&t.repo, "git fetch -q");
    let s = now(&t).await;
    let new = s.there[0].clone();
    assert_eq!((new.notes.as_str(), &s.agreed), ("New.", &vec![old.clone()]), "it waits for the user");
    assert_eq!(notes("shared-2").await, "Old.");

    // The agent can't say yes. It can't choose what the user has not agreed to either.
    merge(&t, &file("New.", "").replace("\"team\"", "\"other\""));
    sh(&t.repo, "git fetch -q");
    now(&t).await;
    let steps = tools(&[("tota_settings", json!({ "op": "set", "changes": [{ "name": "workflow", "value": "project:other" }] })), ("tota_settings", json!({ "op": "set", "changes": [{ "name": "shared", "value": "yes" }] }))]);
    let r = t.done(&t.start(&steps, "ask").await).await;
    assert!(tool(&r, "tota_settings").iter().all(|m| m.ok == Some(false)) && tool(&r, "tota_settings")[0].output.as_ref().unwrap().contains("no such workflow"), "{r:#?}");

    // A yes is for what is on main now, not for what was there a moment ago.
    assert!(agree(&t, &new).await.unwrap_err().contains("changed"));
    merge(&t, &file("New.", ""));
    sh(&t.repo, "git fetch -q");
    now(&t).await;
    agree(&t, &new).await.unwrap();
    assert_eq!(notes("shared-3").await, "New.");

    // Once agreed to, it can, also when the id has capitals.
    merge(&t, &file("New.", "").replace("\"team\"", "\"Other\""));
    sh(&t.repo, "git fetch -q");
    let other = now(&t).await.there[0].clone();
    agree(&t, &other).await.unwrap();
    for name in ["project:Other", "PROJECT:TEAM", "project:other"] {
        let id = t.start(&tools(&[("tota_settings", json!({ "op": "set", "changes": [{ "name": "workflow", "value": name }] }))]), "ask").await;
        t.gate(&id, "setting", json!({ "approved": true })).await;
        t.done(&id).await;
        let want = if name.ends_with("TEAM") { TEAM } else { "project:Other" };
        assert_eq!(t.engine.config().workspaces[&t.place().await].workflow, want);
    }
    shared::answer(&t.engine, &t.place().await, "project:Other", Some(other), false).unwrap();
    let mut c = t.engine.config();
    c.workspaces.get_mut(&t.place().await).unwrap().workflow = TEAM.into();
    t.engine.save_config(c).unwrap();

    // Broken, far too large or gone: it says so, and goes on with what it had, also after a restart.
    for (text, why) in [("[{", "not a list"), (&*" ".repeat(300_000), "larger"), ("[]", "")] {
        merge(&t, text);
        sh(&t.repo, "git fetch -q");
        let s = now(&t).await;
        assert!(s.agreed == [new.clone()] && s.wrong.contains(why) && s.wrong.is_empty() == why.is_empty(), "{s:?}");
    }
    let again = Engine::new(t.engine.paths.home.clone(), Arc::new(|_, _| {}));
    assert_eq!(shared::agreed(&again, &t.place().await), [new]);
    assert_eq!(notes("shared-4").await, "New.");
}

/// Nobody who shares a workflow knows which models the others have.
#[tokio::test(flavor = "multi_thread")]
async fn a_model_that_is_not_here_is_no_reason_to_fail() {
    let Some(t) = setup("shared-model") else { return };
    for (model, here) in [("nope/huge", false), ("claude-code/unheard-of", false), ("mock/eyes", true)] {
        merge(&t, &file("", model));
        sh(&t.repo, "git fetch -q");
        agree(&t, &now(&t).await.there[0]).await.unwrap();
        let name = format!("shared-{model}");
        let id = t.start_with(&flow(&name, json!([[plan(), write("a.txt", "good\n")]]), json!([fine()])), "code", |r| r.flow = TEAM.into()).await;
        let r = t.done(&id).await;
        assert_eq!((reviews(&name), state(&r, "security")), (1, State::Done), "{model}: {r:#?}");
        assert_eq!(marks(&r).iter().filter(|m| m.0 == "security").count(), 2);
        let said = r.messages.iter().find(|m| m.step.as_ref().is_some_and(|s| s.id == "security")).unwrap();
        assert_eq!(said.text.contains(&format!("{model}, which isn't available here")), !here, "{}", said.text);
        assert_eq!(by(&r).reviews[0].model.is_empty(), !here);
    }
}
