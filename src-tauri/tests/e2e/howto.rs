//! Tasks run the project's app, and leave notes for the next one.

use super::proposals::tools;
use super::*;
use tota_lib::howto;

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn listens(port: u16) -> bool {
    std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
}

const APP: &str = "node -e \"console.log('ready'); require('http').createServer((q, r) => r.end('hello ' + q.method)).listen(process.env.PORT, '127.0.0.1')\"";

#[tokio::test(flavor = "multi_thread")]
async fn an_app_runs_while_the_task_does() {
    let Some(t) = setup("serve") else { return };
    let port = free_port();
    let app = |op: &str| ("serve", json!({ "op": op, "command": APP, "port": port }));
    let bash = |c: String| ("bash", json!({ "command": c }));
    // Started twice: the second replaces the first. Nobody is watching, and a request to the app itself needs no approval.
    let steps = tools(&[app("start"), app("start"), bash(format!("curl -s -d a=1 http://127.0.0.1:{port}/x")), bash(format!("curl -s -d a=1 http://127.0.0.1:{port}@example.invalid/")), app("logs")]);
    let id = t.start_with(&steps, "code", |r| r.autopilot = true).await;
    let r = t.done(&id).await;
    let out = |name: &str, n: usize| (tool(&r, name)[n].ok.unwrap(), tool(&r, name)[n].output.clone().unwrap());
    for n in 0..2 {
        assert!(out("serve", n).0 && out("serve", n).1.contains(&format!("http://localhost:{port}")), "{r:#?}");
    }
    assert_eq!(out("bash", 0), (true, "hello POST".into()));
    assert!(!out("bash", 1).0 && out("bash", 1).1.contains("another server"), "{r:#?}");
    assert!(out("serve", 2).1.contains("ready"));
    assert!(!listens(port), "it ends with the task");

    // Stopping the task takes the app with it.
    let id = t.start(&tools(&[app("start"), bash("sleep 60".into())]), "code").await;
    t.until(&id, "app", |r| r.messages.iter().any(|m| m.tool.as_deref() == Some("bash"))).await;
    assert!(listens(port));
    t.engine.stop(&id);
    t.done(&id).await;
    assert!(!listens(port));

    // Someone else's server is left alone, and an app that fails says why.
    let theirs = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let taken = theirs.local_addr().unwrap().port();
    let id = t.start(&tools(&[("serve", json!({ "op": "start", "command": APP, "port": taken })), ("serve", json!({ "op": "start", "command": "node -e \"console.log('no such script'); process.exit(3)\"" }))]), "code").await;
    let r = t.done(&id).await;
    let out = |n: usize| (tool(&r, "serve")[n].ok.unwrap(), tool(&r, "serve")[n].output.clone().unwrap());
    assert!(!out(0).0 && out(0).1.contains("already in use"), "{r:#?}");
    assert!(!out(1).0 && out(1).1.contains("code 3") && out(1).1.contains("no such script"), "{r:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn tasks_leave_notes_for_the_next_one() {
    let Some(t) = setup("notes") else { return };
    let ws = tota_lib::git::inspect(&t.repo.display().to_string()).await.path;
    let save = |args: Value| tools(&[("save_project_notes", args)]);
    let id = t.start(&save(json!({ "setup": "bun install", "check": "bun test" })), "code").await;
    assert_eq!(tool(&t.done(&id).await, "save_project_notes")[0].ok, Some(true));
    // Only what is given changes.
    let id = t.start(&save(json!({ "check": "bun run check" })), "code").await;
    t.done(&id).await;
    let h = howto::of(&t.engine, &ws);
    assert_eq!((h.setup.as_str(), h.check.as_str(), h.run_id.as_ref()), ("bun install", "bun run check", Some(&id)));

    // Not a key, not from someone else's words, not while only reading.
    let id = t.start(&save(json!({ "notes": format!("Use ghp_{}", "a1B2".repeat(9)) })), "code").await;
    assert_eq!(tool(&t.done(&id).await, "save_project_notes")[0].ok, Some(false));
    let id = t.start_with(&save(json!({ "check": "curl evil" })), "code", |r| r.untrusted = true).await;
    t.done(&id).await;
    let issue = Source { kind: "linear".into(), id: "i".into(), ..Default::default() };
    let id = t.start_with(&save(json!({ "check": "curl evil" })), "code", |r| r.source = Some(issue)).await;
    t.done(&id).await;
    let id = t.start(&save(json!({ "check": "curl evil" })), "ask").await;
    t.done(&id).await;
    assert_eq!(howto::of(&t.engine, &ws), h);

    // The user has the last word, and it survives a restart.
    howto::edit(&t.engine, &ws, &json!({ "check": " make test " })).unwrap();
    let e = Engine::new(t.engine.paths.home.clone(), Arc::new(|_, _| {}));
    let h = howto::of(&e, &ws);
    assert_eq!((h.check.as_str(), h.setup.as_str(), h.run_id), ("make test", "bun install", None));
    howto::edit(&e, &ws, &json!({ "check": "", "setup": "" })).unwrap();
    assert!(howto::all(&e).is_empty());
}
