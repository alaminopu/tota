//! Tasks that start and message others.

use super::*;

/// A second project next to the first.
fn other(t: &T) -> PathBuf {
    let dir = t.repo.with_file_name("other");
    std::fs::create_dir_all(&dir).unwrap();
    sh(&dir, "git init -q -b main && git config user.email t@t && git config user.name t && echo o > other.txt && git add -A && git commit -qm init");
    let mut c = t.engine.config();
    c.recent_workspaces = vec![t.repo.display().to_string(), dir.display().to_string()];
    t.engine.save_config(c).unwrap();
    dir
}

fn below(t: &T, id: &str) -> Vec<Run> {
    t.engine.list_runs().iter().filter(|r| r.parent.as_deref() == Some(id)).map(|r| t.engine.get_run(&r.id).unwrap()).collect()
}

fn from(r: &Run) -> Vec<&Message> {
    r.messages.iter().filter(|m| m.from.is_some()).collect()
}

/// The task and everything it set off have come to rest.
async fn quiet(t: &T, id: &str) -> Run {
    for _ in 0..1800 {
        let all = t.engine.list_runs();
        if all.iter().all(|r| !r.active() && r.report_to.is_empty() && !t.engine.held(&r.id)) {
            return t.engine.get_run(id).unwrap();
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("still busy: {:#?}", t.engine.list_runs());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_task_gets_an_answer_from_another_project() {
    let Some(t) = setup("threads") else { return };
    let dir = other(&t);
    let id = t.start("FAN out", "code").await;
    // The user is asked, and sees where it goes.
    let g = t.until(&id, "the question", |r| !r.gates.is_empty()).await.gates[0].clone();
    assert_eq!((g.kind.as_str(), &g.payload["project"], &g.payload["elsewhere"], &g.payload["title"]), ("thread", &json!("other"), &json!(true), &json!("Look there")));
    assert!(below(&t, &id).is_empty(), "nothing starts before that");
    t.gate(&id, "thread", json!({ "approved": true })).await;

    let r = quiet(&t, &id).await;
    let kids = below(&t, &id);
    assert_eq!(kids.len(), 1);
    assert_eq!(kids[0].workspace, t.engine.get_run(&kids[0].id).unwrap().workspace);
    assert!(Path::new(&kids[0].workspace).ends_with("other") && dir.exists() && !kids[0].edits(), "{kids:#?}");
    // The result came by itself, says where it is from, and the task went on with it.
    let said = from(&r);
    assert_eq!(said.len(), 1, "{r:#?}");
    assert!(said[0].text.contains("The answer is 42.") && said[0].from.as_ref().unwrap().id == kids[0].id);
    assert_eq!(r.messages.last().unwrap().text, "Got the result.");

    // Declined, nothing starts.
    let id = t.start("FAN out", "code").await;
    t.gate(&id, "thread", json!({ "approved": false })).await;
    t.done(&id).await;
    assert!(below(&t, &id).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_thread_may_do_no_more_than_the_one_that_starts_it() {
    let Some(t) = setup("threads-access") else { return };
    let dir = other(&t);
    // The project it works in says which workflow its changes go through. Here that is none.
    let mut c = t.engine.config();
    c.workspaces.entry(tota_lib::git::inspect(&dir.display().to_string()).await.path).or_default().workflow = "none".into();
    t.engine.save_config(c).unwrap();
    // On Autopilot nobody is asked. The change in the other project still waits for the user there.
    let id = t.start_with("FAN_CODE", "code", |r| r.autopilot = true).await;
    let r = quiet(&t, &id).await;
    let kid = &below(&t, &id)[0];
    assert!(kid.status == Status::Review && !kid.autopilot && kid.no_ask && kid.pr.is_none() && kid.flow.is_none(), "{kid:#?}");
    assert!(from(&r)[0].text.contains("wait for the user") && !dir.join("hello.txt").exists());

    // A task that only reads can't have others edit for it.
    let id = t.start("FAN_CODE", "ask").await;
    let r = t.done(&id).await;
    assert!(tool(&r, "threads")[0].output.as_ref().unwrap().contains("read-only") && below(&t, &id).is_empty(), "{r:#?}");

    // Nor can it pass work to one that may do more, unless the user says so.
    let strong = t.start_with("PLAIN", "code", |r| r.no_ask = true).await;
    t.done(&strong).await;
    let id = t.start(&format!("THREAD_SEND {strong}"), "code").await;
    let r = t.until(&id, "the question", |r| !r.gates.is_empty()).await;
    assert_eq!((r.gates[0].payload["op"].as_str(), &r.gates[0].payload["auto"]), (Some("send"), &json!(false)));
    t.gate(&id, "thread", json!({ "approved": true })).await;
    let r = quiet(&t, &id).await;
    assert_eq!(from(&t.engine.get_run(&strong).unwrap()).len(), 1);
    assert_eq!(from(&r)[0].text, "Got the result.");
}

#[tokio::test(flavor = "multi_thread")]
async fn outside_text_stays_marked_and_stays_apart() {
    let Some(t) = setup("threads-outside") else { return };
    other(&t);
    let trusted = t.start("PLAIN", "code").await;
    t.done(&trusted).await;
    let start = |p: String| t.start_with(p.leak(), "code", |r| (r.untrusted, r.no_ask) = (true, true));

    // It asks each time, whatever the access is, and what it starts is treated the same way.
    let id = start("FAN out".into()).await;
    let r = t.until(&id, "the question", |r| !r.gates.is_empty()).await;
    assert_eq!((&r.gates[0].payload["auto"], &r.gates[0].payload["kinds"]), (&json!(false), &json!([])));
    t.gate(&id, "thread", json!({ "approved": true })).await;
    quiet(&t, &id).await;
    assert!(below(&t, &id)[0].untrusted);

    // It can't reach or see the user's other work.
    let id = start(format!("THREAD_SEND {trusted}")).await;
    let r = t.done(&id).await;
    assert!(tool(&r, "threads")[0].ok == Some(false) && from(&t.engine.get_run(&trusted).unwrap()).is_empty(), "{r:#?}");
    let r = t.done(&start("THREAD_LIST".into()).await).await;
    let seen = tool(&r, "threads")[0].output.clone().unwrap();
    assert!(!seen.contains(&trusted) && !seen.contains("Projects:"), "{seen}");
    let r = t.done(&t.start("THREAD_LIST", "ask").await).await;
    let seen = tool(&r, "threads")[0].output.clone().unwrap();
    assert!(seen.contains(&trusted) && seen.contains("other"), "{seen}");
}

#[tokio::test(flavor = "multi_thread")]
async fn threads_cannot_keep_each_other_busy_forever() {
    let Some(t) = setup("threads-limit") else { return };
    // With one place, its threads can't answer before it is through.
    let mut c = t.engine.config();
    c.max_concurrent = 1;
    t.engine.save_config(c).unwrap();
    let id = t.start_with("FAN_MANY", "code", |r| r.no_ask = true).await;
    t.until(&id, "the limit", |r| tool(r, "threads").len() > 10 && tool(r, "threads")[10].ok.is_some()).await;
    let mut c = t.engine.config();
    c.max_concurrent = 10;
    t.engine.save_config(c).unwrap();
    let r = quiet(&t, &id).await;
    assert_eq!(below(&t, &id).len(), 10);
    assert!(tool(&r, "threads")[10].output.as_ref().unwrap().contains("since the user last wrote"), "{r:#?}");
    // A word from the user starts the count again. One from a thread does not.
    assert_eq!(r.relays, 10);
    t.engine.send(&id, "PLAIN").unwrap();
    assert_eq!(t.engine.get_run(&id).unwrap().relays, 0);
    t.done(&id).await;

    // The user can start one below a task too. It is on its own, and ends with a deleted parent.
    let kid = t.start_with("PLAIN", "ask", |r| r.parent = Some(id.clone())).await;
    let k = t.done(&kid).await;
    assert!(k.parent.as_deref() == Some(id.as_str()) && k.report_to.is_empty());
    t.engine.delete(&id).await.unwrap();
    // What it may start does not grow when the one above it is gone.
    let grand = t.start_with("FAN_MANY", "ask", |r| r.parent = Some(kid.clone())).await;
    t.engine.set_paused(false);
    while t.engine.get_run(&grand).unwrap().active() {
        match t.engine.get_run(&grand).unwrap().gates.first() {
            Some(g) => drop(t.engine.answer(&grand, &g.id, json!({ "approved": true }))),
            None => tokio::time::sleep(Duration::from_millis(30)).await,
        }
    }
    assert!(below(&t, &grand).is_empty() && tool(&t.engine.get_run(&grand).unwrap(), "threads")[0].output.as_ref().unwrap().contains("this deep"));
    t.engine.send(&kid, "PLAIN").unwrap();
    assert_eq!(t.done(&kid).await.status, Status::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_task_is_not_woken_by_its_threads() {
    let Some(t) = setup("threads-stop") else { return };
    let mut c = t.engine.config();
    c.max_concurrent = 1;
    t.engine.save_config(c).unwrap();
    // With a single slot the thread can only start once its parent lets go of it.
    let id = t.start_with("FAN_SLOW", "code", |r| r.no_ask = true).await;
    t.until(&id, "its thread", |_| !below(&t, &id).is_empty()).await;
    t.engine.stop(&id);
    let r = quiet(&t, &id).await;
    assert_eq!(r.status, Status::Stopped, "{r:#?}");
    assert_eq!((from(&r).len(), r.unsent.len()), (1, 1), "it hears of it when it goes on");
    // Nor by a message from another.
    let other = t.start_with(format!("THREAD_SEND {id}").leak(), "code", |r| r.no_ask = true).await;
    let o = t.done(&other).await;
    let r = t.engine.get_run(&id).unwrap();
    assert!(r.status == Status::Stopped && r.unsent.len() == 2 && tool(&o, "threads")[0].output.as_ref().unwrap().contains("not started again"), "{r:#?}");
    t.engine.send(&id, "PLAIN").unwrap();
    let r = t.done(&id).await;
    assert!(r.unsent.is_empty() && r.status == Status::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_waits_for_a_thread_that_is_gone() {
    let Some(t) = setup("threads-gone") else { return };
    // Stopped before it was done: the parent goes on without it.
    let id = t.start_with("FAN_WAIT", "code", |r| r.no_ask = true).await;
    t.done(&id).await;
    let kid = below(&t, &id)[0].id.clone();
    t.until(&kid, "its question", |r| !r.gates.is_empty()).await;
    t.engine.stop(&kid);
    t.done(&kid).await;
    quiet(&t, &id).await;
    t.engine.send(&id, "FAN_WAIT").unwrap();
    t.until(&id, "to wait", |r| !r.active() && r.relays == 1).await;
    let kid = t.until(&below(&t, &id)[0].id, "its question", |r| !r.gates.is_empty()).await;
    assert!(!kid.report_to.is_empty(), "{kid:#?}");

    // Tota is closed meanwhile. After a start the parent waits for nothing, and hears why.
    let again = Engine::new(t.engine.paths.home.clone(), Arc::new(|_, _| {}));
    let (p, k) = (again.get_run(&id).unwrap(), again.get_run(&kid.id).unwrap());
    assert!(k.report_to.is_empty() && p.unsent.len() == 1 && from(&p).last().unwrap().text.contains("closed"), "{p:#?}");
    let heard = from(&t.engine.get_run(&id).unwrap()).len();
    t.engine.stop(&kid.id);
    t.done(&kid.id).await;
    quiet(&t, &id).await;
    assert_eq!(from(&t.engine.get_run(&id).unwrap()).len(), heard + 1);
}
