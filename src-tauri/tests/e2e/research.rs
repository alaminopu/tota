//! Research: from handing in the parts to the tasks made from them.

use super::proposals::tools;
use super::*;
use tota_lib::store::Part;
use tota_lib::{line, research};

fn part(title: &str, text: &str, needs: &[u64]) -> Value {
    json!({ "title": title, "text": text, "doneWhen": ["It works"], "workflow": "quick", "needs": needs })
}

fn design() -> (&'static str, Value) {
    ("show_page", json!({ "title": "The design", "html": "<p>Do it this way.</p>" }))
}

impl T {
    /// A research that hands in these parts and is done.
    async fn research(&self, parts: Value, f: impl FnOnce(&mut StartRequest)) -> Run {
        let id = self
            .start_with(&tools(&[design(), ("submit_parts", json!({ "parts": parts }))]), "ask", |r| {
                r.research = true;
                f(r);
            })
            .await;
        self.done(&id).await
    }
    fn made(&self, id: &str) -> Vec<Run> {
        let mut all: Vec<Run> = self.engine.list_runs().into_iter().filter(|r| r.parent.as_deref() == Some(id)).collect();
        all.sort_by(|a, b| a.id.cmp(&b.id));
        all.iter().map(|r| self.engine.get_run(&r.id).unwrap()).collect()
    }
}

fn ids(r: &Run) -> Vec<String> {
    r.parts.iter().map(|p| p.id.clone()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn research_reads_and_hands_in_what_fits() {
    let Some(t) = setup("research-in") else { return };
    let e = &t.engine;
    let bad = json!({ "parts": [part("A", "x", &[2]), part("B", "x", &[])] });
    let good = json!({ "parts": [part("A", "ECHO a", &[]), part("B", "ECHO b", &[1])] });
    let steps = tools(&[("submit_parts", good.clone()), design(), ("submit_parts", bad), ("write", json!({ "path": "no.txt", "content": "x" })), ("submit_parts", good)]);
    // Whatever the window asks for, it only reads.
    let id = t.start_with(&steps, "ask", |r| (r.research, r.can_edit, r.no_ask, r.autopilot) = (true, Some(true), true, true)).await;
    let r = t.done(&id).await;
    assert!(!r.edits() && !r.no_ask && !r.autopilot && r.worktree.is_none() && !t.repo.join("no.txt").exists(), "{r:#?}");
    let said: Vec<_> = tool(&r, "submit_parts").iter().map(|m| (m.ok, m.output.clone().unwrap_or_default())).collect();
    assert!(said[0].0 == Some(false) && said[0].1.contains("show_page"), "{said:?}");
    assert!(said[1].0 == Some(false) && said[1].1.contains("no earlier part"), "{said:?}");
    assert!(said[2].0 == Some(true) && said[2].1.contains("Nothing has started"), "{said:?}");
    assert_eq!((r.parts.len(), &r.parts[1].needs), (2, &ids(&r)[..1].to_vec()));
    assert!(t.made(&id).is_empty(), "nothing starts by itself");
    assert!(e.allow_edits(&id, false, false, false).await.unwrap_err().contains("never changes files"));
    assert!(e.start(StartRequest { prompt: "x".into(), mode: "code".into(), workspace: t.repo.display().to_string(), research: true, ..Default::default() }).await.is_err());
    // Another question has no such tool.
    let other = t.done(&t.start(&tools(&[design(), ("submit_parts", json!({ "parts": [part("A", "x", &[])] }))]), "ask").await).await;
    assert!(other.parts.is_empty() && tool(&other, "submit_parts").iter().all(|m| m.ok == Some(false)), "{other:#?}");

    // The user changes one and takes one away.
    let mine = Part { title: "Mine".into(), flow: "bug".into(), ..r.parts[1].clone() };
    research::save(e, &id, mine.clone()).await.unwrap();
    assert!(research::save(e, &id, Part { text: " ".into(), ..mine.clone() }).await.is_err());
    assert!(research::save(e, &id, Part { needs: vec![mine.id.clone()], ..mine.clone() }).await.is_err());
    assert_eq!(e.get_run(&id).unwrap().parts[1], mine);
    research::remove(e, &id, &r.parts[0].id).await.unwrap();
    let left = e.get_run(&id).unwrap().parts;
    assert_eq!(left, [Part { needs: vec![], ..mine }]);
    assert!(research::remove(e, &id, &r.parts[0].id).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn parts_run_in_order_and_one_that_failed_holds_what_needs_it() {
    let Some(t) = setup("research-run") else { return };
    let e = &t.engine;
    let parts = json!([part("Fails", "FAIL", &[]), part("Needs it", "ECHO needy", &[1]), part("Changes", "BUILD it", &[]), part("Builds on it", "ECHO on", &[3]), part("Alone", "ECHO alone", &[]), part("Later", "ECHO later", &[])]);
    let r = t.research(parts, |_| {}).await;
    let (id, all) = (r.id.clone(), ids(&r));
    assert!(research::start(e, &id, &all[1..2]).await.unwrap_err().contains("needs"));
    assert!(t.made(&id).is_empty());

    // Two clicks at once, on all but the last one.
    let (a, b) = tokio::join!(research::start(e, &id, &all[..5]), research::start(e, &id, &all[..5]));
    a.and(b).unwrap();
    let made = t.made(&id);
    assert_eq!(made.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(), ["Fails", "Needs it", "Changes", "Builds on it", "Alone"]);
    let kid = |n: usize| made[n].id.clone();
    let r = e.get_run(&id).unwrap();
    assert_eq!(r.parts.iter().map(|p| p.run.clone()).collect::<Vec<_>>(), (0..5).map(|n| Some(kid(n))).chain([None]).collect::<Vec<_>>());
    assert!(made.iter().all(|r| r.edits() && r.flow.is_none() && !r.untrusted && !r.heard_others && !r.autopilot), "{made:#?}");
    assert!(research::remove(e, &id, &all[0]).await.unwrap_err().contains("has started"));

    // The others go on, past the ones that can't start yet.
    assert_eq!(t.done(&kid(0)).await.status, Status::Error);
    assert_eq!(t.done(&kid(2)).await.status, Status::Review);
    assert_eq!(t.done(&kid(4)).await.status, Status::Done);
    let waits = async |n: usize, why: &str| {
        let r = t.until(&kid(n), why, |r| r.line_why.contains(why)).await;
        assert!(r.lined(), "{r:#?}");
    };
    waits(1, "\u{201c}Fails\u{201d} failed").await;
    waits(3, "your decision on \u{201c}Changes\u{201d}").await;
    // Applied, its files are there for the next one, though nobody has committed them.
    let c = e.changes(&kid(2), false).await.unwrap();
    e.apply(&kid(2), &c.tree).await.unwrap();
    let next = t.done(&kid(3)).await;
    assert!(Path::new(next.worktree.as_ref().unwrap()).join("hello.txt").exists() && next.line_at.is_some(), "{next:#?}");

    // Another Tota on the same data, that was closed before it noted down the first task.
    e.stop(&kid(1));
    let was = t.done(&kid(1)).await;
    let home = t.repo.with_file_name("home-again");
    sh(t.repo.parent().unwrap(), "cp -R home home-again");
    let edit = |id: &str, f: &dyn Fn(&mut Value)| {
        let file = home.join("runs").join(format!("{id}.json"));
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        f(&mut v);
        std::fs::write(file, v.to_string()).unwrap();
    };
    edit(&id, &|v| v["parts"][0]["run"] = Value::Null);
    edit(&was.id, &|v| (v["status"], v["line"], v["lineWhy"]) = (json!("queued"), json!(7), json!("")));
    let again = T { engine: Engine::new(home.clone(), Arc::new(|_, _| {})), repo: t.repo.clone() };
    line::resume(&again.engine);
    research::start(&again.engine, &id, &all).await.unwrap();
    let after = again.made(&id);
    assert_eq!(after.len(), 6, "only the one that was left: {after:#?}");
    assert_eq!(after[..5].iter().map(|r| &r.id).collect::<Vec<_>>(), made.iter().map(|r| &r.id).collect::<Vec<_>>());
    assert_eq!(again.done(&after[5].id).await.status, Status::Done);
    let r = again.until(&kid(1), "the reason", |r| r.line_why.contains("failed")).await;
    assert!(r.lined(), "it still waits after a restart: {r:#?}");
    // The user can start it all the same.
    line::start_now(&again.engine, &kid(1)).unwrap();
    assert_eq!(again.done(&kid(1)).await.status, Status::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_discarded_or_deleted_starts_nothing() {
    let Some(t) = setup("research-gone") else { return };
    let e = &t.engine;
    let r = t.research(json!([part("Changes", "BUILD it", &[]), part("Next", "ECHO next", &[1])]), |_| {}).await;
    research::start(e, &r.id, &ids(&r)).await.unwrap();
    let made = t.made(&r.id);
    t.done(&made[0].id).await;
    e.discard(&made[0].id).await.unwrap();
    t.until(&made[1].id, "discarded", |r| r.lined() && r.line_why.contains("was discarded")).await;
    e.delete(&made[0].id).await.unwrap();
    t.until(&made[1].id, "deleted", |r| r.lined() && r.line_why.contains("was deleted")).await;
    // Handed in again, what has started stays, and the first can be started once more.
    e.send(&r.id, &tools(&[("submit_parts", json!({ "parts": [part("next", "ECHO other", &[]), part("New", "ECHO new", &[1])] }))])).unwrap();
    let r = t.done(&r.id).await;
    assert_eq!(r.parts.iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), ["Changes", "Next", "New"]);
    assert_eq!(r.parts[2].needs, ids(&r)[1..2]);
    research::start(e, &r.id, &ids(&r)[..1]).await.unwrap();
    t.until(&made[1].id, "the new one", |r| r.lined() && r.line_why.contains("Changes")).await;
    line::remove(e, &made[1].id).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn applied_files_reach_a_part_past_one_that_only_looked() {
    let Some(t) = setup("research-chain") else { return };
    let e = &t.engine;
    let r = t.research(json!([part("Changes", "BUILD it", &[]), part("Looks", "ECHO looks", &[1]), part("Last", "ECHO last", &[2])]), |_| {}).await;
    research::start(e, &r.id, &ids(&r)).await.unwrap();
    let made = t.made(&r.id);
    t.done(&made[0].id).await;
    let c = e.changes(&made[0].id, false).await.unwrap();
    e.apply(&made[0].id, &c.tree).await.unwrap();
    assert!(t.done(&made[1].id).await.outcome.is_none());
    let last = t.done(&made[2].id).await;
    assert!(Path::new(last.worktree.as_ref().unwrap()).join("hello.txt").exists(), "{last:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_part_taken_off_the_list_holds_nobody() {
    let Some(t) = setup("research-off") else { return };
    let e = &t.engine;
    let r = t.research(json!([part("Fails", "FAIL", &[]), part("Needs it", "ECHO on", &[1]), part("Late", "ECHO late", &[1])]), |_| {}).await;
    let all = ids(&r);
    research::start(e, &r.id, &all[..2]).await.unwrap();
    let made = t.made(&r.id);
    t.done(&made[0].id).await;
    e.delete(&made[0].id).await.unwrap();
    t.until(&made[1].id, "deleted", |r| r.lined() && r.line_why.contains("was deleted")).await;
    // Nothing starts as if the deleted one had been done.
    assert!(research::start(e, &r.id, &all[2..]).await.unwrap_err().contains("deleted"));
    research::remove(e, &r.id, &all[0]).await.unwrap();
    assert_eq!(t.done(&made[1].id).await.status, Status::Done);
    research::start(e, &r.id, &all[2..]).await.unwrap();
    assert_eq!(t.done(&t.made(&r.id)[1].id).await.status, Status::Done);
}

#[tokio::test(flavor = "multi_thread")]
async fn text_of_others_stays_marked_in_the_parts() {
    let Some(t) = setup("research-others") else { return };
    let e = &t.engine;
    let mut c = e.config();
    c.workspaces.entry(t.place().await).or_default().access = "auto".into();
    e.save_config(c).unwrap();
    let one = || json!([part("A", "ECHO a", &[])]);
    // It began with what others wrote: it asks for each command, whatever the project's tasks may do.
    let r = t.research(one(), |r| r.untrusted = true).await;
    research::start(e, &r.id, &ids(&r)).await.unwrap();
    let kid = &t.made(&r.id)[0];
    assert!(kid.untrusted && !kid.autopilot && !kid.no_ask, "{kid:#?}");
    assert!(kid.messages[0].text.contains("written by someone else") && kid.messages[0].text.ends_with(">>>"), "{kid:#?}");
    // It read a pull request on the way. That leaves the access alone, but the task can't write notes for later ones.
    let id = t.start_with(&tools(&[("pr_read", json!({ "number": 1, "part": "description" })), design(), ("submit_parts", json!({ "parts": one() }))]), "ask", |r| r.research = true).await;
    let r = t.done(&id).await;
    research::start(e, &id, &ids(&r)).await.unwrap();
    let kid = &t.made(&id)[0];
    assert!(kid.heard_others && !kid.untrusted && kid.autopilot && !tota_lib::howto::may_write(kid), "{kid:#?}");
    assert!(kid.messages[0].text.contains("written by someone else"));
    e.stop(&kid.id);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_builds_on_pull_requests_gets_all_that_is_in_them() {
    let Some(t) = setup("research-prs") else { return };
    let e = &t.engine;
    sh(&t.repo, "seq 1 40 > list.txt && git add -A && git commit -qm list");
    let r = t.research(json!([part("A", "ECHO a", &[]), part("B", "ECHO b", &[]), part("On one", "ECHO one", &[1]), part("On both", "ECHO both", &[1, 2])]), |_| {}).await;
    research::start(e, &r.id, &ids(&r)).await.unwrap();
    let made = t.made(&r.id);
    for k in &made {
        t.done(&k.id).await;
    }
    // Branches as pull requests have them. Each changes a line of the same file, and adds one of its own.
    let commit = |branch: &str, from: &str, line: u32| {
        let new = if from.is_empty() { String::new() } else { format!("-b {branch} {from}") };
        let at = if from.is_empty() { branch } else { "" };
        sh(&t.repo, &format!("git checkout -q {new}{at} && awk 'NR=={line}{{print \"{branch}{line}\";next}}1' list.txt > new && mv new list.txt && echo x > {branch}{line}.txt && git add -A && git commit -qm {branch}{line} && git rev-parse HEAD"))
    };
    commit("a", "main", 3);
    let a = commit("a", "", 10);
    let far = commit("far", "main", 35);
    let above = commit("above", "a", 35);
    let clash = commit("clash", "main", 3);
    commit("main", "", 20);
    // It took in what changed on main, so its newest commit is a merge.
    sh(&t.repo, "git checkout -q -b merged a && git merge -q --no-edit main");
    let merged = sh(&t.repo, "git rev-parse HEAD");
    sh(&t.repo, "git checkout -q main");

    let tell = |n: usize, shas: [&str; 2]| {
        let home = t.repo.with_file_name("home-prs");
        let _ = std::fs::remove_dir_all(&home);
        sh(t.repo.parent().unwrap(), "cp -R home home-prs");
        for (k, sha) in made.iter().zip(shas) {
            let file = home.join("runs").join(format!("{}.json", k.id));
            let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
            (v["publishedSha"], v["pr"]) = (json!(sha), json!({ "url": format!("https://github.com/a/b/pull/{}", k.title), "number": 3 }));
            std::fs::write(file, v.to_string()).unwrap();
        }
        let again = Engine::new(home, Arc::new(|_, _| {}));
        research::guidance(&again, &again.get_run(&made[n].id).unwrap())
    };
    let copy = t.repo.with_file_name("copy");
    sh(&t.repo, "git worktree add -q --detach ../copy main");
    // Runs the command it is told, in a copy of main, and gives the lines of the shared file that are not numbers.
    let got = |told: &str| {
        let get = told.split('`').nth(1).unwrap();
        assert!(told.matches('`').count() == 2 && get.starts_with("git merge --squash "), "{told}");
        sh(&copy, "git reset -q --hard && git clean -qfd");
        let ok = Command::new("sh").args(["-c", get]).current_dir(&copy).output().unwrap().status.success();
        assert_eq!(sh(&copy, "git rev-parse HEAD"), sh(&t.repo, "git rev-parse main"), "it leaves the commits to Tota");
        (ok, sh(&copy, "grep '[a-z<>]' list.txt; ls *[0-9].txt").replace('\n', " "))
    };
    let told = tell(2, [&a, &far]);
    assert!(told.contains("pull/A") && !told.contains("pull/B") && !told.contains(&far), "{told}");
    assert_eq!(got(&told), (true, "a3 a10 main20 a10.txt a3.txt main20.txt".into()), "both of its commits");
    assert_eq!(got(&tell(2, [&merged, &far])), (true, "a3 a10 main20 a10.txt a3.txt main20.txt".into()), "also up to a merge");
    // Two that change the same file, on a branch that has moved on.
    for first in [&a, &merged] {
        assert_eq!(got(&tell(3, [first, &far])), (true, "a3 a10 main20 far35 a10.txt a3.txt far35.txt main20.txt".into()));
    }
    // The second was built on the first.
    assert_eq!(got(&tell(3, [&a, &above])), (true, "a3 a10 main20 above35 a10.txt a3.txt above35.txt main20.txt".into()));
    // What really conflicts is there to be settled, with both sides.
    let (ok, has) = got(&tell(3, [&a, &clash]));
    assert!(!ok && has.contains("<<<<<<<") && has.contains("a3 ") && has.contains("clash3 "), "{has}");
}
