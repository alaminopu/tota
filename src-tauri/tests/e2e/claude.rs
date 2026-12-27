//! Tasks that run with Claude Code: a stand-in for it, with Tota's real bridge and tools.

use super::*;

/// Put it where the real one would be found first. Windows can't start a script by its name.
pub fn fake_claude(bin: &Path) {
    let script = include_str!("fake-claude.js");
    if cfg!(windows) {
        let dir = bin.join("node_modules/@anthropic-ai/claude-code");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("cli.js"), script).unwrap();
        std::fs::write(dir.join("package.json"), "{}").unwrap();
    } else {
        let file = bin.join("claude");
        std::fs::write(&file, script).unwrap();
        // Or the one of this repository would make it a module.
        std::fs::write(bin.join("package.json"), "{}").unwrap();
        assert!(Command::new("chmod").arg("+x").arg(&file).status().unwrap().success());
    }
}

/// What the stand-in was started with.
fn started(r: &Run) -> Value {
    let kept: Value = serde_json::from_str(&std::fs::read_to_string(r.session_file.as_ref().unwrap()).unwrap()).unwrap();
    let file = env().unwrap().root.join("claude").join(format!("{}.args.json", kept["session"].as_str().unwrap()));
    serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_code_builds_with_totas_tools_and_goes_on_later() {
    let Some(b) = setup("claude-build") else { return };
    let mut c = b.engine.config();
    c.agent = "claude-code".into();
    c.claude_effort = "high".into();
    b.engine.save_config(c).unwrap();
    sh(&b.repo, "echo 'Use tabs here.' > AGENTS.md && git add -A && git commit -qm words");
    let id = b.start("BUILD it", "code").await;
    let r = b.done(&id).await;
    assert_eq!(r.status, Status::Review, "{r:#?}");
    assert_eq!(r.model.as_deref(), Some("claude-code/default"));
    assert!(r.evidence.is_some() && r.steps == 3, "{r:#?}");
    assert!(r.messages.iter().any(|m| m.role == "assistant" && m.text == "All done."));
    assert_eq!(std::fs::read_to_string(Path::new(r.worktree.as_ref().unwrap()).join("hello.txt")).unwrap().replace("\r\n", "\n"), "hello\n");
    if cfg!(target_os = "macos") {
        let bash = tool(&r, "bash")[0].output.clone().unwrap();
        assert!(bash.contains("DENIED"), "sandbox did not hold: {bash}");
    }
    // The user's plan pays, so nothing was spent.
    assert_eq!((r.cost_usd, b.engine.spent_today()), (0.0, 0.0));

    let s = started(&r);
    let args: Vec<&str> = s["args"].as_array().unwrap().iter().filter_map(|a| a.as_str()).collect();
    for needed in ["--restricted", "--strict-mcp-config", "--disable-slash-commands"] {
        assert!(args.contains(&needed), "{args:?}");
    }
    assert!(args.windows(2).any(|w| w == ["--tools", ""]) && args.windows(2).any(|w| w == ["--effort", "high"]), "{args:?}");
    assert_eq!(s["leaked"], json!([]), "a key would be billed instead of the plan");
    assert!(s["prompt"].as_str().unwrap().contains("Use tabs here."));
    assert!(!Path::new(s["cwd"].as_str().unwrap()).starts_with(tota_lib::util::real_path(&b.repo).unwrap()));

    b.engine.send(&id, "MORE please").unwrap();
    let r = b.done(&id).await;
    assert!(r.messages.iter().any(|m| m.text == "users=2"), "{r:#?}");
    assert!(started(&r)["args"].as_array().unwrap().contains(&json!("--resume")));

    let folder = b.engine.paths.worker().join(format!("{id}.claude"));
    assert!(folder.exists());
    b.engine.delete(&id).await.unwrap();
    assert!(!folder.exists() && !Path::new(r.session_file.as_ref().unwrap()).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_code_waits_for_a_plan_and_can_be_stopped() {
    let Some(b) = setup("claude-plan") else { return };
    let id = b.start_with("PLAN it", "code", |r| {
        r.plan_first = true;
        r.model = Some("claude-code/opus".into());
    }).await;
    let r = b.until(&id, "the plan", |r| !r.gates.is_empty()).await;
    assert_eq!(r.model.as_deref(), Some("claude-code/opus"));
    let tree = PathBuf::from(r.worktree.as_ref().unwrap());
    assert!(!tree.join("early.txt").exists());
    b.gate(&id, "plan", json!({ "approved": true })).await;
    let r = b.done(&id).await;
    assert!(tree.join("late.txt").exists() && r.status == Status::Review, "{r:#?}");

    let id = b.start_with("PLAN again", "code", |r| {
        r.plan_first = true;
        r.model = Some("claude-code/opus".into());
    }).await;
    b.until(&id, "the plan", |r| !r.gates.is_empty()).await;
    b.engine.stop(&id);
    assert_eq!(b.done(&id).await.status, Status::Stopped);
}

fn said(r: &Run, words: &str) -> bool {
    r.messages.iter().any(|m| m.text.contains(words))
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_code_says_when_it_can_not_be_used() {
    let Some(b) = setup("claude-no") else { return };
    let with = |m: &'static str| move |r: &mut StartRequest| r.model = Some(format!("claude-code/{m}"));
    let id = b.start_with("BUILD it", "code", with("signed-out")).await;
    let r = b.done(&id).await;
    assert!(r.status == Status::Error && said(&r, "Run `claude` in a terminal"), "{r:#?}");

    // Tools of its own would get around every check.
    let id = b.start_with("BUILD it", "code", with("own-tools")).await;
    let r = b.done(&id).await;
    assert!(r.status == Status::Error && said(&r, "guardrails"), "{r:#?}");
    assert_eq!(r.steps, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_code_can_be_let_to_edit_and_a_plan_has_no_spending_limit() {
    let Some(b) = setup("claude-edit") else { return };
    let id = b.start_with("MORE first", "ask", |r| r.model = Some("claude-code/opus".into())).await;
    assert!(b.done(&id).await.worktree.is_none());

    // pi used up the day's money, which the plan does not need.
    let paid = b.start("MORE of pi", "ask").await;
    assert!(b.done(&paid).await.cost_usd > 0.0);
    let mut c = b.engine.config();
    c.daily_cap_usd = 0.0001;
    b.engine.save_config(c).unwrap();
    assert!(b.engine.send(&paid, "MORE").unwrap_err().contains("spending limit"));

    b.engine.allow_edits(&id, false, false, false).await.unwrap();
    b.engine.send(&id, "BUILD it").unwrap();
    let r = b.done(&id).await;
    assert!(r.status == Status::Review && r.files_changed == 1, "{r:#?}");
    assert!(started(&r)["args"].as_array().unwrap().contains(&json!("--resume")));
    assert!(started(&r)["prompt"].as_str().unwrap().contains(r.worktree.as_ref().unwrap().as_str()));
}

/// Uses the Claude Code on this computer, and a little of the account it is signed in with.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn live_claude() {
    let model = std::env::var("TOTA_LIVE_CLAUDE").expect("set TOTA_LIVE_CLAUDE to a model, such as haiku");
    let Some(b) = setup("claude-live") else { return };
    sh(&b.repo, "printf 'def total(prices):\\n    return sum(prices) + 1\\n' > cart.py && git add -A && git commit -qm cart");
    let model = format!("claude-code/{model}");
    let id = b.start_with("cart.py adds 1 to every total. Fix it, run it once with python3 to check, and submit evidence.", "code", |r| r.model = Some(model)).await;
    for _ in 0..240 {
        let r = b.engine.get_run(&id).unwrap();
        if !r.active() || !r.gates.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    let show = |r: &Run| {
        eprintln!("{:?} model={:?} cost={} steps={}", r.status, r.model, r.cost_usd, r.steps);
        for m in &r.messages {
            eprintln!("[{} {}] {} => {}", m.role, m.tool.as_deref().unwrap_or(""), m.text, m.output.as_deref().unwrap_or(""));
        }
    };
    let r = b.engine.get_run(&id).unwrap();
    show(&r);
    assert_eq!(r.status, Status::Review);
    assert!(r.evidence.is_some() && b.engine.changes(&id, false).await.unwrap().diff.contains("+    return sum(prices)"));

    b.engine.send(&id, "Without using tools: which file did you just change?").unwrap();
    let before = r.messages.len();
    let r = b.done(&id).await;
    show(&r);
    assert!(r.messages[before..].iter().any(|m| m.role == "assistant" && m.text.contains("cart.py")));
}
