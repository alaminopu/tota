//! The agent manages projects, tasks and connections, when the user asks for it.

use super::proposals::tools;
use super::*;
use tota_lib::own;

fn yes() -> Value {
    json!({ "approved": true })
}

fn change(r: &Run, n: usize) -> &Message {
    r.messages.iter().filter(|m| m.change.is_some()).nth(n).unwrap_or_else(|| panic!("{r:#?}"))
}

impl T {
    /// Tell a new task to do one thing, and give what came of it.
    async fn asks(&self, name: &str, args: Value, answer: Option<Value>) -> (String, Run) {
        let id = self.start(&tools(&[(name, args)]), "ask").await;
        if let Some(a) = answer {
            self.gate(&id, "setting", a).await;
        }
        let r = self.done(&id).await;
        let said = tool(&r, name)[0].output.clone().unwrap_or_default();
        (said, r)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_agent_looks_after_the_list_of_projects() {
    let Some(t) = setup("manage-projects") else { return };
    let e = &t.engine;
    let here = t.place().await;
    e.update_config(|c| {
        c.recent_workspaces = vec![here.clone()];
        c.active_workspace = here.clone();
        c.set_up_projects = true;
        Ok(())
    })
    .unwrap();
    let shop = t.repo.parent().unwrap().join("shop");
    std::fs::create_dir_all(shop.join("src")).unwrap();
    sh(&shop, "git init -q -b main");
    let add = |p: &Path| json!({ "op": "add", "path": p.display().to_string() });

    // Not without the user's word, and a folder inside a repository is the whole one.
    let (_, r) = t.asks("tota_projects", add(&shop.join("src")), Some(json!({ "approved": false }))).await;
    assert!(e.config().recent_workspaces.len() == 1 && r.messages.iter().all(|m| m.change.is_none()));
    let (said, r) = t.asks("tota_projects", add(&shop.join("src")), Some(yes())).await;
    let path = tota_lib::git::inspect(&shop.display().to_string()).await.path;
    assert_eq!(e.config().recent_workspaces, [path.clone(), here.clone()], "{said}");
    assert!(e.config().workspaces[&path].set_up_due && e.config().active_workspace == here, "the open one stays open");
    for (wrong, why) in [(shop.join("nope"), "no folder"), (e.paths.home.join("sessions"), "off limits"), ("shop".into(), "whole path")] {
        let (said, _) = t.asks("tota_projects", add(&wrong), None).await;
        assert!(said.contains(why), "{said}");
    }
    own::undo(e, &r.id, &change(&r, 0).id).await.unwrap();
    assert_eq!(e.config().recent_workspaces, std::slice::from_ref(&here));

    // What belongs to a project goes with it, and comes back with it.
    let routine: Routine = serde_json::from_value(json!({ "id": "r1", "title": "Morning", "enabled": true, "workspace": here, "mode": "ask", "instruction": "x", "trigger": { "kind": "schedule", "dailyAt": "09:00" } })).unwrap();
    e.update_routines(|all| all.push(routine)).unwrap();
    e.update_config(|c| {
        c.recent_workspaces.push(path.clone());
        c.desk.projects = [("ENG".to_string(), here.clone()), ("#ops".to_string(), here.clone()), ("OPS".to_string(), path.clone())].into();
        Ok(())
    })
    .unwrap();
    let (list, _) = t.asks("tota_projects", json!({ "op": "list" }), None).await;
    assert!(list.contains("this one") && list.contains("gets #ops, ENG"), "{list}");
    let id = t.start(&tools(&[("tota_projects", json!({ "op": "remove", "project": "app" }))]), "ask").await;
    let g = t.until(&id, "the question", |r| !r.gates.is_empty()).await.gates[0].clone();
    assert!(g.payload["rows"].to_string().contains("Morning") && g.payload["rows"].to_string().contains("#ops, ENG"), "{}", g.payload);
    t.gate(&id, "setting", yes()).await;
    let r = t.done(&id).await;
    let c = e.config();
    assert!(c.recent_workspaces == [path.clone()] && c.active_workspace == path && c.desk.projects["ENG"].is_empty() && c.desk.projects["OPS"] == path && !e.routines()[0].enabled, "{r:#?}");
    // Given to another project since: that stays.
    e.update_config(|c| Ok(c.desk.projects.insert("ENG".into(), path.clone()))).unwrap();
    own::undo(e, &id, &change(&r, 0).id).await.unwrap();
    let c = e.config();
    assert!(c.recent_workspaces == [here.clone(), path.clone()] && c.active_workspace == here && c.desk.projects["ENG"] == path && c.desk.projects["#ops"] == here && e.routines()[0].enabled);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_agent_looks_after_tasks_and_the_queue() {
    let Some(t) = setup("manage-tasks") else { return };
    let e = &t.engine;
    let here = t.place().await;
    let busy = t.start("SLEEP 600", "code").await;
    t.until(&busy, "start", |r| r.status == Status::Running).await;
    e.update_config(|c| {
        c.workspaces.entry(here.clone()).or_default().access = "plan".into();
        Ok(())
    })
    .unwrap();

    // The user reads every word of what is to be started. It starts with the access they chose for the project.
    let new = json!({ "op": "add", "tasks": [{ "title": "First", "prompt": "ECHO one" }, { "prompt": "ECHO two", "mode": "ask" }, { "title": "Third", "prompt": "ECHO three", "mode": "ask" }] });
    let id = t.start(&tools(&[("tota_tasks", new.clone())]), "ask").await;
    let g = t.until(&id, "the question", |r| !r.gates.is_empty()).await.gates[0].clone();
    for has in ["First", "ECHO one", "ECHO two", "ECHO three", "Only reads", "after a plan"] {
        assert!(g.payload.to_string().contains(has), "{has}: {}", g.payload);
    }
    let mut other = new.clone();
    (other["tool"], other["tasks"][0]["prompt"]) = (json!("tota_tasks"), json!("ECHO something else"));
    t.gate(&id, "setting", yes()).await;
    let r = t.done(&id).await;
    assert_eq!(own::act(e, &id, &other).await["ok"], json!(false), "only what was shown");
    assert!(change(&r, 0).change.as_ref().unwrap().fixed && own::undo(e, &id, &change(&r, 0).id).await.is_err());
    let queue = || {
        let mut all = e.runs_where(|r| r.lined());
        all.sort_by_key(|r| r.line);
        all
    };
    let q = queue();
    assert_eq!(q.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(), ["First", "ECHO two", "Third"]);
    assert!(q[0].plan_first && q[0].edits() && !q[1].edits() && q.iter().all(|r| r.parent.is_none()));
    let (first, two, third) = (q[0].id.clone(), q[1].id.clone(), q[2].id.clone());

    // Read only stays read only, also for a Code task.
    e.update_config(|c| {
        c.workspaces.get_mut(&here).unwrap().access = "read".into();
        Ok(())
    })
    .unwrap();
    let (_, r) = t.asks("tota_tasks", json!({ "op": "add", "tasks": [{ "title": "Reads", "prompt": "ECHO reads" }] }), Some(yes())).await;
    let reads = queue().pop().unwrap();
    assert!(reads.title == "Reads" && !reads.edits() && change(&r, 0).change.as_ref().unwrap().rows[0].to.contains("only reads"));
    tota_lib::line::remove(e, &reads.id).await.unwrap();

    // Another order needs no asking, and can be undone.
    let (list, _) = t.asks("tota_tasks", json!({ "op": "list" }), None).await;
    assert!(list.contains(&third) && list.contains("in the queue"), "{list}");
    let (_, r) = t.asks("tota_tasks", json!({ "op": "order", "ids": [third] }), None).await;
    let order = || queue().iter().map(|r| r.id.clone()).collect::<Vec<_>>();
    assert_eq!(order(), [third.clone(), first.clone(), two.clone()]);
    own::undo(e, &r.id, &change(&r, 0).id).await.unwrap();
    assert_eq!(order(), [first.clone(), two.clone(), third.clone()]);

    // Taking out, starting now, stopping.
    t.asks("tota_tasks", json!({ "op": "unqueue", "ids": [first] }), Some(yes())).await;
    assert!(e.get_run(&first).is_err());
    t.asks("tota_tasks", json!({ "op": "start_now", "ids": [two] }), None).await;
    assert_eq!(t.done(&two).await.status, Status::Done);
    let (said, _) = t.asks("tota_tasks", json!({ "op": "delete", "ids": [busy] }), None).await;
    assert!(said.contains("Stop it first"), "{said}");
    t.asks("tota_tasks", json!({ "op": "stop", "ids": [busy] }), Some(yes())).await;
    assert_eq!(t.done(&busy).await.status, Status::Stopped);
    t.done(&third).await;

    // Putting away and back, and for good.
    let (_, r) = t.asks("tota_tasks", json!({ "op": "archive", "ids": [two, third] }), None).await;
    assert!(e.get_run(&two).unwrap().archived && e.get_run(&third).unwrap().archived);
    own::undo(e, &r.id, &change(&r, 0).id).await.unwrap();
    assert!(!e.get_run(&two).unwrap().archived);
    let (_, r) = t.asks("tota_tasks", json!({ "op": "delete", "ids": [two, busy] }), Some(yes())).await;
    assert!(e.get_run(&two).is_err() && e.get_run(&busy).is_err() && e.get_run(&third).is_ok());
    // Never itself.
    let me = own::check(e, &r.id, &json!({ "tool": "tota_tasks", "op": "delete", "ids": [r.id] })).await;
    assert!(me["ok"] == false && me["text"].as_str().unwrap().contains("this task"), "{me}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_agent_adds_connections_but_never_keys() {
    let Some(t) = setup("manage-connections") else { return };
    let e = &t.engine;
    let url = format!("http://127.0.0.1:{}/mcp", env().unwrap().port);
    let add = |name: &str, url: &str| json!({ "op": "add", "name": name, "url": url });

    let (said, r) = t.asks("tota_connections", add("Tracker", &url), Some(yes())).await;
    assert!(said.contains("Sign in button") && e.mcp.list()[0]["status"] == "signin", "{said}");
    // Off is less, on is more.
    t.asks("tota_connections", json!({ "op": "off", "name": "tracker" }), None).await;
    assert!(!e.mcp.servers()[0].enabled);
    // Changed since it was added, so that is not taken back.
    assert!(own::undo(e, &r.id, &change(&r, 0).id).await.unwrap_err().contains("changed again"));
    t.asks("tota_connections", json!({ "op": "on", "name": "Tracker" }), Some(yes())).await;
    assert!(e.mcp.servers()[0].enabled);
    let (_, r) = t.asks("tota_connections", json!({ "op": "remove", "name": "Tracker" }), Some(yes())).await;
    assert!(e.mcp.servers().is_empty());
    own::undo(e, &r.id, &change(&r, 0).id).await.unwrap();
    assert_eq!(e.mcp.servers()[0].name, "Tracker");
    let (list, _) = t.asks("tota_connections", json!({ "op": "list" }), None).await;
    assert!(list.contains("Tracker [waiting") && list.contains("Slack: ") && list.contains("Notion"), "{list}");

    // Keys, programs and open addresses are up to the user.
    for (args, why) in [
        (add("Keyed", "https://example.com/mcp?key=abc"), "may be a key"),
        (add("Keyed", "https://me:pw@example.com/mcp"), "may be a key"),
        (add("Plain", "http://example.com/mcp"), "https://"),
        (add("Slack", ""), "needs a key"),
        (add("Grafana", ""), "needs a key"),
        (add("Whatever", ""), "doesn't know"),
    ] {
        let (said, _) = t.asks("tota_connections", args, None).await;
        assert!(said.contains(why), "{why}: {said}");
    }
    assert_eq!(e.mcp.servers().len(), 1);
}
