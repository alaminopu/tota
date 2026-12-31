//! What tools made: a task starts with it, and gives it back.

use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn a_task_starts_warm_and_gives_its_space_back() {
    let Some(mut t) = setup("warm") else { return };
    let put = |at: &std::path::Path, text: &str| {
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    };
    std::fs::write(t.repo.join(".gitignore"), "node_modules\ntarget\n.env\nsetups\n").unwrap();
    for f in ["package.json", "web/package.json"] {
        put(&t.repo.join(f), "{}");
    }
    sh(&t.repo, "git add -A && git commit -qm tools");
    // Made by a tool, as what is beside it says. The last three are not: no Cargo.toml, a secret, and not in the commit.
    for f in ["node_modules/a/index.js", "web/node_modules/b/index.js", "target/debug/app", ".env", "new/node_modules/c.js"] {
        put(&t.repo.join(f), "from the project");
    }
    put(&t.repo.join("new/package.json"), "{}");
    let ws = tota_lib::git::inspect(&t.repo.display().to_string()).await.path;
    let mut c = t.engine.config();
    c.workspaces.insert(ws, WorkspaceConfig { setup_command: "echo set>>setups".into(), ..Default::default() });
    t.engine.save_config(c).unwrap();

    let id = t.start("BUILD it", "code").await;
    let r = t.done(&id).await;
    let copy = PathBuf::from(r.worktree.clone().unwrap());
    let there = |f: &str| copy.join(f).exists();
    let mac = cfg!(target_os = "macos");
    assert_eq!([there("node_modules/a/index.js"), there("web/node_modules/b/index.js")], [mac, mac]);
    assert!(!there("target") && !there(".env") && !there("new"));
    assert_eq!(r.files_changed, 1, "{r:#?}");
    // What the task does with it is its own business.
    put(&copy.join("node_modules/a/index.js"), "changed");
    assert_eq!(std::fs::read_to_string(t.repo.join("node_modules/a/index.js")).unwrap(), "from the project");

    // Nothing happens on the same day, nor while a terminal is open there.
    tota_lib::warm::cool(&t.engine).await;
    assert!(there("node_modules"));
    let file = t.engine.paths.run(&id);
    let mut saved: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let old = saved["updatedAt"].as_u64().unwrap() - tota_lib::warm::LEFT_ALONE_MS - 1000;
    saved["updatedAt"] = json!(old);
    std::fs::write(&file, saved.to_string()).unwrap();
    let again = |t: &mut T| t.engine = Engine::new(t.engine.paths.home.clone(), Arc::new(|_, _| {}));
    again(&mut t);
    let term = t.engine.term_open(&id, 80, 24, false).unwrap();
    tota_lib::warm::cool(&t.engine).await;
    assert!(there("node_modules"));
    t.engine.term_write(&id, term.key, "exit\r").unwrap();
    again(&mut t);

    // Then it goes, and only that. It is no news about the task.
    tota_lib::warm::cool(&t.engine).await;
    let r = t.engine.get_run(&id).unwrap();
    assert!(r.cold && r.updated_at == old && !there("node_modules") && there("hello.txt") && there("setups") && there("package.json"), "{r:#?}");
    assert!(!t.engine.paths.worktrees().join(".trash").exists() && t.repo.join("node_modules/a/index.js").exists());

    // Going on with it makes it ready again.
    t.engine.send(&id, "MORE").unwrap();
    let r = t.done(&id).await;
    assert_eq!((r.cold, tool(&r, "setup").len(), there("node_modules/a/index.js")), (false, 2, mac), "{r:#?}");

    // So does one whose copy somebody deleted.
    std::fs::remove_dir_all(&copy).unwrap();
    t.engine.send(&id, "MORE").unwrap();
    let r = t.done(&id).await;
    assert_eq!((tool(&r, "setup").len(), there("node_modules/a/index.js")), (3, mac), "{r:#?}");
}
