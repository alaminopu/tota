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

/// Needs Chrome or a browser like it, which a computer without one skips.
#[tokio::test(flavor = "multi_thread")]
async fn the_agent_sees_the_app_and_so_does_the_user() {
    if inside_a_task() {
        return;
    }
    let Some(t) = setup("look") else { return };
    let port = free_port();
    std::fs::write(t.repo.join("page.html"), "<title>Shop</title><button onclick=\"document.title='Paid'; this.textContent='Thanks'\">Pay</button><script>console.error('no prices')</script>").unwrap();
    sh(&t.repo, "git add -A && git commit -qm page");
    let app = "node -e \"require('http').createServer((q, r) => r.end(require('fs').readFileSync('page.html'))).listen(process.env.PORT, '127.0.0.1')\"";
    let look = |args: Value| ("look", args);
    let steps = tools(&[
        ("serve", json!({ "op": "start", "command": app, "port": port })),
        look(json!({ "caption": "The shop", "url": format!("http://127.0.0.1:{port}/") })),
        look(json!({ "caption": "After paying", "script": "document.querySelector('button').click(); return document.title", "width": 390 })),
        look(json!({ "caption": "Elsewhere", "url": "https://example.com" })),
        look(json!({ "caption": "Broken", "script": "nothing.here" })),
    ]);
    let id = t.start(&steps, "code").await;
    let r = t.done(&id).await;
    let all = tool(&r, "look");
    let out = |n: usize| (all[n].ok.unwrap(), all[n].output.clone().unwrap_or_default());
    if out(0).1.contains("No Chrome") {
        assert!(std::env::var("CI").is_err(), "CI has a browser");
        return;
    }
    assert!(out(0).0 && out(0).1.contains("Shop") && out(0).1.contains("no prices"), "{r:#?}");
    assert!(out(1).0 && out(1).1.contains("The script returned: \"Paid\"") && out(1).1.contains("No errors"), "{r:#?}");
    assert!(!out(2).0 && out(2).1.contains("Only pages on this computer"), "{r:#?}");
    assert!(!out(3).0 && out(3).1.contains("nothing is not defined"), "{r:#?}");
    let picture = t.engine.shot(&id, &all[1].id).unwrap();
    assert!(picture.starts_with("data:image/png;base64,iVBOR") && picture.len() > 1000);
    assert!(t.engine.shot(&id, &all[2].id).is_err() && t.engine.shot(&id, "../../config").is_err());
    // The browser dies in between: it says so, and the next page opens in a new one.
    // Elsewhere this could hit the browsers of the user's own tasks, so there it has to be asked for.
    let page = format!("http://127.0.0.1:{port}/");
    let kill = "pkill -9 -f \"[t]ota-browser-.*about:blank\" || true; sleep 1";
    if cfg!(target_os = "linux") || std::env::var("KILL_BROWSERS").is_ok() {
        let steps = tools(&[
            ("serve", json!({ "op": "start", "command": app, "port": port })),
            look(json!({ "caption": "One", "url": page })),
            ("bash", json!({ "command": kill })),
            look(json!({ "caption": "Two" })),
            look(json!({ "caption": "Three", "url": page })),
        ]);
        let r = t.done(&t.start(&steps, "code").await).await;
        let all = tool(&r, "look");
        assert!(all[1].ok == Some(false) && all[1].output.as_ref().unwrap().contains("browser closed"), "{r:#?}");
        assert_eq!(all[2].ok, Some(true), "{r:#?}");
    }

    // From an outside message, opening a page needs the user's OK.
    let steps = tools(&[("serve", json!({ "op": "start", "command": app, "port": port })), look(json!({ "caption": "The shop", "url": page }))]);
    let asked = t.start_with(&steps, "code", |r| r.untrusted = true).await;
    t.gate(&asked, "command", json!({ "approved": true })).await;
    t.gate(&asked, "command", json!({ "approved": false })).await;
    assert_eq!(tool(&t.done(&asked).await, "look")[0].ok, Some(false));

    t.engine.delete(&id).await.unwrap();
    assert!(!t.engine.paths.shots(&id).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_project_is_set_up_without_anyone_watching() {
    let Some(t) = setup("setup-alone") else { return };
    let ws = tota_lib::git::inspect(&t.repo.display().to_string()).await.path;
    let boxed = boxed();
    let before = sh(&t.repo, "git branch --list");

    // The agent here does nothing with those instructions, so it finds nothing out and says so.
    let first = howto::begin(&t.engine, &ws, true).await.unwrap();
    assert_eq!(first.is_some(), boxed, "only a sandbox makes it safe to start by itself");
    let r = match first {
        Some(r) => r,
        None => howto::begin(&t.engine, &ws, false).await.unwrap().unwrap(),
    };
    let (a, b) = tokio::join!(howto::begin(&t.engine, &ws, false), howto::begin(&t.engine, &ws, false));
    assert_eq!(a.unwrap().unwrap().id, b.unwrap().unwrap().id, "two clicks start one");
    let r = t.done(&r.id).await;
    assert!(r.status == Status::Error && r.title == "Set up app" && r.worktree.is_none(), "{r:#?}");
    assert!(howto::begin(&t.engine, &ws, true).await.unwrap().is_none(), "it is not paid for again by itself");

    // Nothing asks, nothing is kept but the notes. Not even at the step limit.
    let mut c = t.engine.config();
    c.max_steps_per_run = 3;
    t.engine.save_config(c).unwrap();
    let bash = |c: &str| ("bash", json!({ "command": c }));
    let note = |setup: &str| ("save_project_notes", json!({ "setup": setup, "check": "true" }));
    let steps = [note("cp $TOTA_WORKSPACE/.env ."), note("echo yes > installed.txt"), bash("sudo true"), bash("echo x > left.txt"), ("ask_user", json!({ "question": "Which?" })), bash("true"), bash("true"), bash("true")];
    let id = t.start_with(&tools(&steps), "code", |r| r.sets_up = true).await;
    let r = t.done(&id).await;
    assert!(r.status == Status::Done && r.worktree.is_none() && r.branch.is_none() && r.files_changed == 0, "{r:#?}");
    assert_eq!(tool(&r, "save_project_notes").iter().map(|m| m.ok.unwrap()).collect::<Vec<_>>(), [false, true]);
    // Tota said no there, not the user, and the agent has to know which.
    let no = tool(&r, "bash")[0];
    assert!(!no.ok.unwrap() && no.output.as_ref().unwrap().starts_with("Not allowed while nobody is watching"), "{no:#?}");
    assert_eq!((sh(&t.repo, "git branch --list"), sh(&t.repo, "git status --porcelain")), (before, String::new()));

    // Going on with it makes it a task like any other.
    t.engine.send(&id, &tools(&[bash("echo x > kept.txt")])).unwrap();
    let r = t.done(&id).await;
    assert!(r.status == Status::Review && !r.sets_up && r.files_changed > 0, "{r:#?}");
    t.engine.delete(&id).await.unwrap();

    // Later tasks start with it installed. One that stopped working doesn't hold them up.
    let made = |r: &Run| Path::new(r.worktree.as_ref().unwrap()).join("installed.txt").exists();
    let r = t.done(&t.start("Hello", "code").await).await;
    assert_eq!((made(&r), r.messages.iter().any(|m| m.tool.as_deref() == Some("setup"))), (boxed, boxed));
    howto::edit(&t.engine, &ws, &json!({ "setup": "exit 3" })).unwrap();
    let r = t.done(&t.start("Hello", "code").await).await;
    assert!(r.status == Status::Done && !made(&r), "{r:#?}");
}
