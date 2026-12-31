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
    // Only the one this agent started. Other tests and the user's own tasks have theirs.
    let page = format!("http://127.0.0.1:{port}/");
    let kill = "pkill -9 -P $PPID -f 'tota-browser-.*about:blank' || echo none; sleep 1";
    let later = "P=$PPID; (sleep 4; pkill -9 -P $P -f 'tota-browser-.*about:blank') > /dev/null 2>&1 &";
    if cfg!(target_os = "linux") || std::env::var("KILL_BROWSERS").is_ok() {
        let steps = tools(&[
            ("serve", json!({ "op": "start", "command": app, "port": port })),
            look(json!({ "caption": "One", "url": page })),
            ("bash", json!({ "command": kill })),
            look(json!({ "caption": "Two" })),
            look(json!({ "caption": "Three", "url": page })),
            ("bash", json!({ "command": later })),
            look(json!({ "caption": "Four", "record": true, "script": "for (let i = 0; i < 25; i++) await pause()" })),
            look(json!({ "caption": "Five", "url": page })),
        ]);
        let r = t.done(&t.start(&steps, "code").await).await;
        let all = tool(&r, "look");
        assert!(all[1].ok == Some(false) && all[1].output.as_ref().unwrap().contains("browser closed"), "{r:#?}");
        assert_eq!(all[2].ok, Some(true), "{r:#?}");
        // Also in the middle of a recording, and at once.
        assert!(all[3].ok == Some(false) && all[3].output.as_ref().unwrap().contains("browser closed"), "{r:#?}");
        assert!(all[4].ok == Some(true) && all[4].at - all[3].at < 15_000, "{r:#?}");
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

/// Thirty seconds of steps fit. One that never ends still leaves the picture and a video of what it did.
#[tokio::test(flavor = "multi_thread")]
async fn a_recording_that_takes_too_long_is_kept_until_there() {
    if inside_a_task() {
        return;
    }
    let one = async |name: &str, script: &str, after: &str| {
        let t = setup(name)?;
        let port = free_port();
        std::fs::write(t.repo.join("app.cjs"), "require('http').createServer((q, r) => r.end('<title>Box</title>box<script>if (performance.getEntriesByType(\"navigation\")[0].type === \"reload\") console.error(\"loaded again\")</script>')).listen(process.env.PORT, '127.0.0.1')").unwrap();
        sh(&t.repo, "git add -A && git commit -qm page");
        let steps = tools(&[
            ("serve", json!({ "op": "start", "command": "node app.cjs", "port": port })),
            ("look", json!({ "caption": "Long", "url": format!("http://127.0.0.1:{port}/"), "record": true, "script": script })),
            ("look", json!({ "caption": "After", "script": after })),
        ]);
        let id = t.start(&steps, "code").await;
        let r = t.done(&id).await;
        let m = tool(&r, "look")[0].clone();
        let said = m.output.clone().unwrap_or_default();
        if said.contains("No Chrome") {
            assert!(std::env::var("CI").is_err(), "CI has a browser");
            return None;
        }
        assert!(m.ok == Some(true) && m.video && t.engine.shot(&id, &m.id).is_ok() && t.engine.video(&id, &m.id).is_ok(), "{r:#?}");
        Some((said, tool(&r, "look")[1].output.clone().unwrap_or_default()))
    };
    let (full, endless) = tokio::join!(one("full", "window.n = 0; for (let i = 0; i < 30; i++) await pause(), n++; return 'all of it'", "return n"),
        // It would go on in the page while the next one runs.
        one("endless", "window.n = 0; for (;;) await pause(200), window.n++", "const at = window.n; await pause(1000); return at === window.n ? 'ended' : 'goes on'"));
    if let (Some((full, kept)), Some((endless, after))) = (full, endless) {
        assert!(full.contains("all of it") && !full.contains("ends there"), "{full}");
        assert!(endless.contains("the video ends there") && endless.contains("can play the video"), "{endless}");
        assert!(endless.contains("No errors in its console"), "what ending it brings is not of the recording: {endless}");
        assert!(kept.contains("returned: 30") && after.contains("returned: \"ended\""), "{kept} {after}");
    }
}

/// Records with the browser for real, and has a browser play what the window would get.
#[tokio::test(flavor = "multi_thread")]
async fn the_user_can_play_a_video_of_the_steps() {
    if inside_a_task() {
        return;
    }
    let Some(t) = setup("record") else { return };
    let port = free_port();
    let film = t.repo.parent().unwrap().join("film.txt");
    std::fs::write(t.repo.join("page.html"), "<title>Box</title><body style='margin:0;background:#fff'><div style='position:absolute;top:0;left:0;width:200px;height:400px;background:#00f'></div>").unwrap();
    std::fs::write(t.repo.join("play.html"), "<title>Play</title><video muted></video>").unwrap();
    // Shows both pages and the video. Asked to, it closes the window of this task's browser that makes the video.
    let app = r#"const fs = require('fs'), os = require('os'), port = process.env.PORT;
const close = async () => {
  for (const d of fs.readdirSync(os.tmpdir()).filter((d) => d.startsWith('tota-browser-'))) try {
    const at = 'http://127.0.0.1:' + fs.readFileSync(`${os.tmpdir()}/${d}/DevToolsActivePort`, 'utf8').split('\n')[0] + '/json/';
    const pages = await (await fetch(at + 'list')).json();
    if (!pages.some((p) => p.url.includes(`:${port}/`))) continue;
    for (const p of pages.filter((p) => p.url === 'about:blank')) return (await fetch(at + 'close/' + p.id)).text();
  } catch {}
  return 'nothing to close';
};
const read = (f) => (fs.existsSync(f) ? fs.readFileSync(f) : '');
require('http').createServer(async (q, r) => r.end(q.url === '/close' ? await close() : read(q.url === '/video' ? process.env.FILM : '.' + q.url))).listen(port, '127.0.0.1');"#;
    std::fs::write(t.repo.join("app.cjs"), app).unwrap();
    sh(&t.repo, "git add -A && git commit -qm page");
    let serve = ("serve", json!({ "op": "start", "command": format!("FILM='{}' node app.cjs", film.display()), "port": port }));
    let look = |args: Value| ("look", args);
    let page = |p: &str| format!("http://127.0.0.1:{port}/{p}");
    let steps = tools(&[
        serve.clone(),
        look(json!({ "caption": "The box moves", "url": page("page.html"), "width": 800, "height": 400, "record": true,
            "script": "document.querySelector('div').style.left = '600px'; await pause(1500); return 'moved'" })),
        look(json!({ "caption": "No steps", "record": true })),
        look(json!({ "caption": "Broken", "script": "nothing.here", "record": true })),
        look(json!({ "caption": "Cut off", "script": "return await (await fetch('/close')).text()", "record": true })),
        look(json!({ "caption": "Once more", "script": "return 'still works'", "record": true, "width": 391 })),
        look(json!({ "caption": "Only a picture", "script": "return document.title" })),
    ]);
    let id = t.start(&steps, "code").await;
    let r = t.done(&id).await;
    let all = tool(&r, "look");
    let out = |n: usize| all[n].output.clone().unwrap_or_default();
    if out(0).contains("No Chrome") {
        assert!(std::env::var("CI").is_err(), "CI has a browser");
        return;
    }
    assert!(all[0].video && out(0).contains("The user can play the video") && out(0).contains("returned: \"moved\""), "{r:#?}");
    assert!(all[1].ok == Some(false) && !all[1].video && out(1).contains("Give the script"), "{r:#?}");
    assert!(all[2].ok == Some(false) && !all[2].video && out(2).contains("nothing is not defined"), "{r:#?}");
    // It says so when there is no video, and the picture is there all the same.
    assert!(all[3].ok == Some(true) && !all[3].video && out(3).contains("could not be recorded") && out(3).contains("closing"), "{r:#?}");
    assert!(all[4].video && out(4).contains("still works"), "{r:#?}");
    assert!(all[5].ok == Some(true) && !all[5].video && !out(5).contains("video"), "{r:#?}");
    for m in [0, 3, 4, 5] {
        assert!(t.engine.shot(&id, &all[m].id).unwrap().starts_with("data:image/png;base64,iVBOR"));
    }
    assert!(t.engine.video(&id, &all[5].id).is_err() && t.engine.video(&id, "../../config").is_err());
    let video = t.engine.video(&id, &all[0].id).unwrap();

    // Played back, it starts with the box on the left, ends with it on the right, and takes as long as the steps did.
    std::fs::write(&film, &video).unwrap();
    let play = "const v = document.querySelector('video'); const on = (e) => new Promise((ok, no) => { v.addEventListener(e, ok, { once: true }); setTimeout(() => no(new Error('no ' + e)), 20000); }); \
        const ready = on('loadeddata'); v.src = await (await fetch('/video')).text(); await ready; \
        const c = document.createElement('canvas'); [c.width, c.height] = [800, 400]; const g = c.getContext('2d'); \
        const box = () => { g.drawImage(v, 0, 0); return [100, 700].map((x) => { const [r, , b] = g.getImageData(x, 200, 1, 1).data; return b > 150 && r < 90 ? 'box' : 'empty'; }).join(); }; \
        const there = on('seeked'); v.currentTime = 0.01; await there; const first = box(); const ended = on('ended'); await v.play(); await ended; return [v.videoWidth, v.videoHeight, first, box(), v.currentTime].join(' ')";
    let steps = tools(&[serve.clone(), look(json!({ "caption": "Played", "url": page("play.html"), "script": play }))]);
    let r = t.done(&t.start(&steps, "code").await).await;
    let said = tool(&r, "look")[0].output.clone().unwrap_or_default();
    let (_, said) = said.split_once("returned: \"").unwrap_or_else(|| panic!("{r:#?}"));
    let said: Vec<&str> = said.split('"').next().unwrap().split(' ').collect();
    println!("{} of {} bytes: {said:?}", video.split(',').next().unwrap(), video.len() * 3 / 4);
    assert_eq!(said[..4], ["800", "400", "box,empty", "empty,box"]);
    // One second before the steps, one and a half of them and as much after. A busy computer takes longer.
    let length: f64 = said[4].parse().unwrap();
    assert!((3.5..15.0).contains(&length), "{length}");

    // Claude Code gets the same through Tota's bridge.
    let mut c = t.engine.config();
    c.agent = "claude-code".into();
    t.engine.save_config(c).unwrap();
    let steps = tools(&[serve, look(json!({ "caption": "Claude's", "url": page("page.html"), "script": "await pause(200)", "record": true }))]);
    let r = t.done(&t.start(&steps, "code").await).await;
    let m = tool(&r, "look")[0];
    assert!(r.model.as_deref().is_some_and(|m| m.starts_with("claude-code")) && m.video, "{r:#?}");
    assert!(t.engine.video(&r.id, &m.id).unwrap().starts_with("data:video/"));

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
