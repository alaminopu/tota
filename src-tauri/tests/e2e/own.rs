//! The agent changes Tota itself: settings, routines and rules.

use super::proposals::tools;
use super::*;
use tota_lib::own;

fn set(name: &str, value: &str) -> (&'static str, Value) {
    ("tota_settings", json!({ "op": "set", "changes": [{ "name": name, "value": value }] }))
}

fn changes(r: &Run) -> Vec<&Message> {
    r.messages.iter().filter(|m| m.change.is_some()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_agent_changes_settings_when_asked() {
    let Some(t) = setup("own-settings") else { return };
    let here = t.place().await;
    let cfg = || t.engine.config();

    // Harmless, or less than before: done at once.
    let id = t.start(&tools(&[set("theme", "dark"), set("dollars_per_day", "5"), ("tota_settings", json!({ "op": "get" }))]), "ask").await;
    let r = t.done(&id).await;
    assert!(cfg().theme == "dark" && cfg().daily_cap_usd == 5.0, "{r:#?}");
    assert_eq!(changes(&r).len(), 2);
    assert!(tool(&r, "tota_settings")[2].output.as_ref().unwrap().contains("theme = Dark"));

    // More freedom: shown first, also when the task asks nothing else.
    let steps = tools(&[("tota_settings", json!({ "op": "set", "changes": [{ "name": "access", "value": "auto" }, { "name": "dollars_per_day", "value": "0" }] }))]);
    let id = t.start_with(&steps, "code", |r| (r.autopilot, r.no_ask) = (true, true)).await;
    let g = t.until(&id, "the question", |r| !r.gates.is_empty()).await.gates[0].clone();
    assert_eq!((g.kind.as_str(), &g.payload["rows"][0]["from"], &g.payload["rows"][0]["to"], &g.payload["rows"][1]["to"]), ("setting", &json!("Edit"), &json!("Autopilot"), &json!("No limit")));
    assert!(cfg().daily_cap_usd == 5.0 && !cfg().workspaces.contains_key(&here), "nothing changes before that");
    // Without the user's word it is refused, whoever says it was given.
    let args = &g.payload["args"];
    assert_eq!(own::act(&t.engine, &id, args).await["ok"], json!(false));
    t.gate(&id, "setting", json!({ "approved": true })).await;
    let r = t.done(&id).await;
    assert!(cfg().workspaces[&here].access == "auto" && cfg().daily_cap_usd == 0.0, "{r:#?}");
    assert_eq!(own::act(&t.engine, &id, args).await["text"], json!("It is already set like that."));

    // Undone as one, once, and never over something newer.
    let m = changes(&r)[0].id.clone();
    own::undo(&t.engine, &id, &m).await.unwrap();
    own::undo(&t.engine, &id, &m).await.unwrap();
    assert!(cfg().workspaces[&here].access.is_empty() && cfg().daily_cap_usd == 5.0);
    assert!(changes(&t.engine.get_run(&id).unwrap())[0].change.as_ref().unwrap().undone);

    // Declined, and what it may not touch.
    let id = t.start(&tools(&[set("tasks_at_once", "9"), set("sandbox", "off"), set("theme", "pink"), set("issues", "do")]), "ask").await;
    t.gate(&id, "setting", json!({ "approved": false })).await;
    let r = t.done(&id).await;
    assert!(tool(&r, "tota_settings").iter().all(|m| m.ok == Some(false)) && changes(&r).is_empty(), "{r:#?}");
    assert!(cfg().max_concurrent != 9 && cfg().theme == "dark" && tool(&r, "tota_settings")[3].output.as_ref().unwrap().contains("turns it on"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_gets_its_own_levels_and_undo_does_not_undo_the_user() {
    let Some(t) = setup("own-levels") else { return };
    let here = t.place().await;
    let mut c = t.engine.config();
    c.desk.on = true;
    t.engine.save_config(c).unwrap();
    let steps = tools(&[("tota_settings", json!({ "op": "set", "project": "this", "changes": [{ "name": "reviews", "value": "do" }, { "name": "issues", "value": "off" }] }))]);
    let id = t.start(&steps, "ask").await;
    t.gate(&id, "setting", json!({ "approved": true })).await;
    let r = t.done(&id).await;
    let level = |c: &tota_lib::store::Config| json!(c.workspaces[&here].levels);
    let now = level(&t.engine.config());
    assert_eq!((&now["reviews"], &now["issues"], &now["mentions"]), (&json!("do"), &json!("off"), &json!("prepare")), "{r:#?}");
    assert_eq!(json!(t.engine.config().desk)["reviews"], json!("prepare"), "the others keep theirs");

    // The window saves a copy it read before: it hears what is there now, and nothing is lost.
    let mut old = t.engine.config();
    old.rev -= 1;
    old.notifications = false;
    let (saved, value) = t.engine.offer_config(old).unwrap();
    assert!(!saved && value.notifications && t.engine.config().notifications);
    let mut fresh = value;
    fresh.workspaces.get_mut(&here).unwrap().levels = None;
    assert!(t.engine.offer_config(fresh).unwrap().0);
    // The user has changed it since.
    assert!(own::undo(&t.engine, &id, &changes(&r)[0].id).await.unwrap_err().contains("changed again"));
    assert_eq!(level(&t.engine.config()), Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_agent_looks_after_routines_and_rules() {
    let Some(t) = setup("own-routines") else { return };
    let routine = |extra: Value| {
        let mut a = json!({ "op": "save", "title": "Morning", "instruction": "Check the builds" });
        a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        ("tota_routines", a)
    };
    // It asks, whatever the access is.
    let id = t.start_with(&tools(&[routine(json!({ "daily_at": "9:00", "days": "Friday, mon", "mode": "code", "autopilot": true }))]), "code", |r| (r.autopilot, r.no_ask) = (true, true)).await;
    let r = t.until(&id, "the question", |r| !r.gates.is_empty()).await;
    assert!(r.gates[0].payload["rows"].to_string().contains("Mon, Fri at 09:00") && r.gates[0].payload["rows"].to_string().contains("on Autopilot") && t.engine.routines().is_empty());
    t.gate(&id, "setting", json!({ "approved": true })).await;
    let made = t.done(&id).await;
    let now = t.engine.routines();
    assert!(now.len() == 1 && now[0].enabled && now[0].autopilot && now[0].trigger.days == [1, 5] && now[0].trigger.kind == "schedule" && now[0].created_at > 0, "{made:#?}");

    // Off without asking. On, and what it does, only with it.
    let rid = now[0].id.clone();
    let id = t.start(&tools(&[("tota_routines", json!({ "op": "save", "id": rid, "enabled": false })), ("tota_routines", json!({ "op": "save", "id": rid, "enabled": true }))]), "ask").await;
    let r = t.until(&id, "the question", |r| !r.gates.is_empty()).await;
    assert!(!t.engine.routines()[0].enabled && r.gates[0].payload["op"] == "edit");
    t.gate(&id, "setting", json!({ "approved": false })).await;
    let r = t.done(&id).await;
    // The one that made it can't be undone past the change since. The change can.
    assert!(own::undo(&t.engine, &made.id, &changes(&made)[0].id).await.is_err());
    own::undo(&t.engine, &id, &changes(&r)[0].id).await.unwrap();
    assert!(t.engine.routines()[0].enabled);
    own::undo(&t.engine, &made.id, &changes(&made)[0].id).await.unwrap();
    assert!(t.engine.routines().is_empty());

    // Wrong ones never reach the user. One that can't start yet says so.
    let id = t.start(&tools(&[routine(json!({})), routine(json!({ "every_minutes": 1 })), routine(json!({ "daily_at": "9:00", "days": "someday" })), routine(json!({ "starts_from": "linear", "label": "fix" }))]), "ask").await;
    t.gate(&id, "setting", json!({ "approved": true })).await;
    let r = t.done(&id).await;
    let out = tool(&r, "tota_routines");
    assert!(out[0].ok == Some(false) && out[1].ok == Some(false) && out[2].ok == Some(false) && out[3].output.as_ref().unwrap().contains("Linear is not connected"), "{r:#?}");

    // A rule reaches later tasks once the user agreed, and can be taken back.
    let id = t.start(&tools(&[("tota_rules", json!({ "op": "add", "rule": "Never edit old migrations", "project": "all" })), ("tota_rules", json!({ "op": "add", "rule": "Never edit old migrations" }))]), "ask").await;
    assert!(t.until(&id, "the question", |r| !r.gates.is_empty()).await.gates[0].payload["text"] == "Never edit old migrations" && t.engine.config().memory.is_empty());
    t.gate(&id, "setting", json!({ "approved": true })).await;
    let r = t.done(&id).await;
    let rules = t.engine.config().memory;
    assert!(rules.len() == 1 && rules[0].workspace.is_empty() && rules[0].id.starts_with("m-"), "{r:#?}");
    let id2 = t.start(&tools(&[("tota_rules", json!({ "op": "edit", "id": rules[0].id, "rule": "Add a new migration instead" })), ("tota_rules", json!({ "op": "remove", "id": rules[0].id }))]), "ask").await;
    t.gate(&id2, "setting", json!({ "approved": true })).await;
    t.gate(&id2, "setting", json!({ "approved": true })).await;
    let r2 = t.done(&id2).await;
    assert!(t.engine.config().memory.is_empty(), "{r2:#?}");
    for m in changes(&r2).iter().rev() {
        own::undo(&t.engine, &id2, &m.id).await.unwrap();
    }
    assert_eq!(t.engine.config().memory[0].rule, "Never edit old migrations");
    own::undo(&t.engine, &id, &changes(&r)[0].id).await.unwrap();
    assert!(t.engine.config().memory.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_task_the_user_talks_to_changes_tota() {
    let Some(t) = setup("own-who") else { return };
    let steps = tools(&[set("theme", "dark")]);
    let mut all = vec![];
    let issue = |r: &mut StartRequest| r.source = Some(serde_json::from_value(json!({ "kind": "linear", "id": "1", "label": "ENG-1" })).unwrap());
    for change in [issue, |r: &mut StartRequest| r.untrusted = true, |r: &mut StartRequest| r.routine_id = Some("r-1".into()), |r: &mut StartRequest| r.desk_key = Some("k".into())] {
        let id = t.start_with(&steps, "ask", change).await;
        t.done(&id).await;
        all.push(id);
    }
    // Nor one that such a task started.
    let below = all[2].clone();
    let id = t.start_with(&steps, "ask", |r| r.parent = Some(below)).await;
    t.done(&id).await;
    all.push(id.clone());
    for id in &all {
        let r = t.engine.get_run(id).unwrap();
        assert!(changes(&r).is_empty() && !own::may(&t.engine, &r), "{r:#?}");
        assert_eq!(own::check(&t.engine, id, &json!({ "tool": "tota_settings", "op": "get" })).await["ok"], json!(false));
    }
    // Deleting that one makes it no more the user's own.
    t.engine.delete(&all[2]).await.unwrap();
    assert!(!own::may(&t.engine, &t.engine.get_run(&id).unwrap()));
    // One of the user's own, until someone else is heard in it.
    let id = t.start("hi", "ask").await;
    let mut r = t.done(&id).await;
    assert!(own::may(&t.engine, &r));
    r.heard_others = true;
    assert!(!own::may(&t.engine, &r));
    // A thread of its own that reports back is no stranger. One that read what others wrote is.
    let main = id.clone();
    for (issue, ok) in [(false, true), (true, false)] {
        let child = t.start_with("hi", "ask", |r| {
            r.parent = Some(main.clone());
            r.untrusted = issue;
        });
        let child = t.done(&child.await).await;
        t.engine.tell(&main, "Done.", Some(&child)).unwrap();
        let r = t.done(&main).await;
        assert!(r.messages.iter().any(|m| m.from.is_some()));
        assert_eq!(own::may(&t.engine, &r), ok, "{r:#?}");
    }
    assert!(t.engine.config().theme.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn settings_for_all_projects_name_no_project() {
    let Some(t) = setup("own-all") else { return };
    let id = t.start("hi", "ask").await;
    t.done(&id).await;
    let get = async |project: Value| own::check(&t.engine, &id, &json!({ "tool": "tota_settings", "op": "get", "project": project })).await.to_string();
    let (all, this) = (get(json!("all")).await, get(Value::Null).await);
    assert!(all.contains("tasks_at_once") && !all.contains("For the project"), "{all}");
    assert!(this.contains("For the project app"), "{this}");
}
