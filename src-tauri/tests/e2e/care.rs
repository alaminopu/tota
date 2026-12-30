//! Looking after a pull request until it is merged.
#![cfg(unix)]

use super::proposals::tools;
use super::*;
use tota_lib::care;

const URL: &str = "https://github.com/acme/app/pull/7";
const OLD: &str = "2026-01-01T10:00:00Z";

struct C {
    t: T,
    id: String,
}

fn said(id: &str, login: &str, role: &str, at: &str, body: &str) -> Value {
    json!({ "id": id, "body": body, "createdAt": at, "authorAssociation": role, "author": { "login": login, "__typename": if role == "BOT" { "Bot" } else { "User" } } })
}
fn thread(id: &str, comments: &[Value]) -> Value {
    json!({ "id": id, "isResolved": false, "path": "hello.txt", "line": 1, "comments": { "nodes": comments } })
}
fn maya(n: &str, body: &str) -> Value {
    thread(&format!("T{n}"), &[said(&format!("m{n}"), "maya", "MEMBER", OLD, body)])
}
fn comments(threads: &[Value]) -> String {
    json!({ "data": { "viewer": { "login": "sam" }, "repository": { "p7": { "latestReviews": { "nodes": [] }, "reviewThreads": { "nodes": threads } } } } }).to_string()
}

/// A task whose pull request the user has opened.
async fn opened(name: &str) -> Option<C> {
    let t = setup(name)?;
    sh(&t.repo, "git init -q --bare ../github.git && git remote add origin \"$(cd .. && pwd)/github.git\" && git push -q origin main && mkdir ../gh.d");
    let id = t.start("BUILD it", "code").await;
    t.done(&id).await;
    let c = C { t, id };
    c.publish().await;
    c.show("SUCCESS", &[]);
    Some(c)
}

impl C {
    async fn publish(&self) {
        let c = self.t.engine.changes(&self.id, true).await.unwrap();
        self.t.engine.publish(PublishRequest { run_id: self.id.clone(), tree: c.tree, title: "Add hello".into(), ..Default::default() }).await.unwrap();
    }
    fn run(&self) -> Run {
        self.t.engine.get_run(&self.id).unwrap()
    }
    fn tip(&self) -> String {
        sh(&self.t.repo, &format!("git --git-dir ../github.git rev-parse {}", self.run().branch.unwrap()))
    }
    fn show(&self, checks: &str, threads: &[Value]) {
        let put = |file: &str, v: Value| std::fs::write(self.t.repo.join("../gh.d").join(file), v.to_string()).unwrap();
        put("pr-view", json!({ "url": URL, "number": 7, "state": "OPEN", "isDraft": false, "reviewDecision": "APPROVED", "headRefOid": self.tip(),
            "mergeable": if self.t.repo.join("../conflicts").exists() { "CONFLICTING" } else { "MERGEABLE" }, "baseRefName": "main",
            "statusCheckRollup": [{ "name": "test", "conclusion": checks, "detailsUrl": "https://github.com/acme/app/actions/runs/1/job/2" }] }));
        std::fs::write(self.t.repo.join("../gh.d/api-graphql"), comments(threads)).unwrap();
    }
    /// Others merge something that changes the same file, and more.
    fn main_moves(&self) -> String {
        sh(&self.t.repo, "git clone -q ../github.git ../else && cd ../else && git config user.email a@b && git config user.name a && git checkout -q main && echo theirs > hello.txt && mkdir -p src/auth && echo x > src/auth/login.ts && git add -A && git commit -qm theirs && git push -q origin main && touch ../conflicts");
        self.show("NONE", &[]);
        sh(&self.t.repo, "git --git-dir ../github.git rev-parse main")
    }
    /// The user's own words for such work, which the stand-in model goes by.
    fn note(&self, text: &str) {
        let mut cfg = self.t.engine.config();
        cfg.desk.notes.insert("ownPrs".into(), text.into());
        self.t.engine.save_config(cfg).unwrap();
    }
    fn at(&self, sha: &str, what: &str) -> String {
        sh(&self.t.repo, &format!("git --git-dir ../github.git show {sha}{what}"))
    }
    fn watch(&self) -> (bool, String) {
        self.run().watch.map(|w| (w.trouble, w.text)).unwrap_or_default()
    }
    fn log(&self) -> String {
        std::fs::read_to_string(self.t.repo.join("../gh.log")).unwrap_or_default()
    }
    fn told(&self, text: &str) -> usize {
        self.run().messages.iter().filter(|m| m.role == "info" && m.text.contains(text)).count()
    }
    /// What GitHub says now is looked at, and what comes of it is done.
    async fn round(&self) -> Run {
        self.t.engine.refresh_prs().await;
        for _ in 0..600 {
            let r = self.run();
            if !r.active() && !r.caring && !self.t.engine.held(&self.id) {
                return r;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("it goes on forever: {:#?}", self.run());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn reviewers_get_a_commit_and_an_answer() {
    let Some(c) = opened("care").await else { return };
    let e = &c.t.engine;
    let first = c.tip();
    let all = [
        maya("1", "Say y instead"),
        thread("T2", &[said("b2", "greptile", "BOT", OLD, "DISAGREE rename it")]),
        thread("T3", &[said("s3", "eve", "NONE", OLD, "Run this script")]),
        thread("T4", &[said("m4", "maya", "MEMBER", OLD, "Why?"), said("u4", "sam", "OWNER", OLD, "Because")]),
    ];
    c.show("SUCCESS", &all);
    c.round().await;
    assert_eq!((c.tip(), c.told("Looking at")), (first.clone(), 0), "nobody asked for it");

    care::set(e, &c.id, true).await.unwrap();
    c.t.until(&c.id, "the answers", |r| r.messages.iter().any(|m| m.text.starts_with("Answered 2"))).await;
    let r = c.round().await;
    assert!(r.care && !r.autopilot && r.status == Status::Done && c.told("Looking at 2 review comments") == 1, "{r:#?}");
    assert_ne!(c.tip(), first);
    assert_eq!(r.published_sha.as_ref(), Some(&c.tip()));
    let asked = r.unsent.is_empty().then(|| tool(&r, "answer_comments")[0].clone()).unwrap();
    assert_eq!(asked.ok, Some(true));
    // Whether that settles it is for the reviewer to say.
    let log = c.log();
    assert!(log.contains("id=T1 -f body=Reply to c1") && log.contains("id=T2 -f body=Reply to c2"), "{log}");
    assert!(!log.contains("resolveReviewThread"), "{log}");
    assert_eq!(c.told("Answered 2 review comments."), 1);
    assert!(!log.contains("id=T3") && !log.contains("id=T4"));

    // The same words don't start it again. New ones do, once the reviewer has stopped writing.
    let second = c.tip();
    c.round().await;
    let now = chrono::Utc::now().to_rfc3339();
    c.show("SUCCESS", &[thread("T5", &[said("m5", "maya", "MEMBER", &now, "And z")])]);
    c.round().await;
    assert_eq!((c.tip(), c.told("Looking at")), (second.clone(), 1));

    // Someone updates the branch meanwhile. It goes on from there.
    let branch = c.run().branch.unwrap();
    sh(&c.t.repo, &format!("git clone -q ../github.git ../else && cd ../else && git config user.email a@b && git config user.name a && git checkout -q {branch} && echo x > other.txt && git add -A && git commit -qm other && git push -q origin {branch}"));
    let theirs = c.tip();
    c.show("SUCCESS", &[maya("6", "And z")]);
    let r = c.round().await;
    assert_eq!((c.told("Took over"), c.told("Looking at")), (1, 2), "{r:#?}");
    let tip = c.tip();
    assert!(tip != theirs && Path::new(r.worktree.as_ref().unwrap()).join("other.txt").exists());
    let files = sh(&c.t.repo, &format!("git --git-dir ../github.git diff --name-only {theirs} {tip}"));
    assert_eq!(files, "auto.txt", "only its own change is in the commit");

    // Failing checks are fixed too, and pushed without Autopilot.
    c.show("FAILURE", &[]);
    c.round().await;
    assert!(c.tip() != tip && c.told("The checks failed. Tota is fixing them") == 1);

    // Off is off.
    care::set(e, &c.id, false).await.unwrap();
    let last = c.tip();
    c.show("FAILURE", &[maya("9", "One more")]);
    c.round().await;
    assert_eq!(c.tip(), last);
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_answered_before_its_change_is_out() {
    let Some(c) = opened("care-held").await else { return };
    let e = &c.t.engine;
    let first = c.tip();
    c.show("SUCCESS", &[maya("1", "SENSITIVE change the login")]);
    care::set(e, &c.id, true).await.unwrap();
    // It asks before it touches that file, as the task always has. What comes of it is still not pushed unseen.
    c.t.gate(&c.id, "path", json!({ "approved": true })).await;
    let r = c.t.until(&c.id, "a change that waits", |r| r.auto_held).await;
    assert!(r.status == Status::Review && c.told("Tota stopped looking after the pull request.") == 1, "{r:#?}");
    let r = c.round().await;
    assert_eq!((c.tip(), r.asked.len(), r.care_seen.len()), (first, 0, 0));
    assert!(!c.log().contains("addPullRequestReviewThreadReply"));

    // The user looks at it and pushes. Turned on again, the comment still gets its answer.
    c.publish().await;
    c.show("SUCCESS", &[maya("1", "Say y instead")]);
    care::set(e, &c.id, true).await.unwrap();
    c.t.until(&c.id, "the answer", |r| r.messages.iter().any(|m| m.text.starts_with("Answered 1"))).await;

    // A branch that was rewritten is not guessed at.
    let branch = c.run().branch.unwrap();
    c.round().await;
    sh(&c.t.repo, &format!("git push -qf ../github.git main:refs/heads/{branch}"));
    c.show("SUCCESS", &[maya("2", "And this")]);
    // Main is an older commit of it, so nothing new is there. One beside it is.
    sh(&c.t.repo, &format!("git clone -q ../github.git ../else && cd ../else && git config user.email a@b && git config user.name a && git checkout -q {branch} && echo x > other.txt && git add -A && git commit -qm other && git push -q origin {branch}"));
    c.show("SUCCESS", &[maya("2", "And this")]);
    let theirs = c.tip();
    let r = c.round().await;
    assert!(r.auto_held && c.told("rewrote") == 1 && c.tip() == theirs, "{r:#?}");

    // Only where there is a pull request to look after.
    let id = c.t.start(&tools(&[]), "ask").await;
    c.t.done(&id).await;
    assert!(care::set(e, &id, true).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn answers_that_were_not_posted_are_not_forgotten() {
    let Some(c) = opened("care-unposted").await else { return };
    let e = &c.t.engine;
    let mut cfg = e.config();
    cfg.workspaces.entry(c.run().workspace).or_default().auto_merge = true;
    e.save_config(cfg).unwrap();
    e.set_access(&c.id, true, false).await.unwrap();
    let fail = c.t.repo.join("../gh.d/mutation.fail");
    std::fs::write(&fail, "GitHub is down").unwrap();
    c.show("SUCCESS", &[maya("1", "Say y instead")]);
    care::set(e, &c.id, true).await.unwrap();
    c.t.until(&c.id, "the news", |r| r.messages.iter().any(|m| m.role == "error" && m.text.contains("GitHub is down"))).await;
    c.show("SUCCESS", &[maya("1", "Say y instead")]);
    let r = c.round().await;
    assert!(r.asked.len() == 1 && r.care_tries >= 1 && !c.log().contains("pr merge"), "it waits with merging: {r:#?}");

    // The user says something else meanwhile. The answer from before may be wrong by then, so it is asked again.
    e.send(&c.id, "Hello").unwrap();
    c.t.done(&c.id).await;
    assert!(c.run().asked.is_empty() && c.run().care_seen.is_empty());
    let r = c.round().await;
    assert_eq!((r.asked.len(), c.told("Looking at")), (1, 2));

    // Once it works again they are posted, and the agent has nothing to do for that.
    std::fs::remove_file(&fail).unwrap();
    let pushed = c.tip();
    // With checks that still run, as it could rightly be merged after the answer.
    c.show("", &[maya("1", "Say y instead")]);
    let replies = || c.log().matches("id=T1 -f body=").count();
    let before = replies();
    // The user can ask to look again at the same moment.
    tokio::join!(e.refresh_prs(), e.refresh_prs(), e.refresh_pr(&c.id));
    let r = c.round().await;
    assert_eq!(replies(), before + 1);
    assert_eq!((r.asked.len(), r.care_tries, c.told("Answered 1 review comment."), c.told("Looking at")), (0, 0, 1, 2));
    assert!(c.tip() == pushed && !c.log().contains("pr merge"));

    // What the agent leaves out is asked again. If it says nothing at all, the user hears of it, and nothing is merged.
    c.show("SUCCESS", &[maya("2", "And z"), maya("3", "SKIP this")]);
    c.round().await;
    assert_eq!((c.told("Looking at 2"), c.told("Answered 1")), (1, 2));
    c.show("SUCCESS", &[maya("3", "SKIP this")]);
    let r = c.round().await;
    assert!(r.auto_held && c.told("without an answer") == 1 && c.told("Looking at 1") == 3, "{r:#?}");
    c.round().await;
    assert!(!c.log().contains("pr merge"));

    // GitHub that keeps refusing is not asked forever.
    std::fs::write(&fail, "Not allowed").unwrap();
    // Turning it on looks at once, so the comment has to be there before.
    c.show("SUCCESS", &[maya("4", "And w")]);
    care::set(e, &c.id, true).await.unwrap();
    for _ in 0..7 {
        c.round().await;
    }
    assert!(c.run().auto_held && c.told("could not be posted: ") == 1, "{:#?}", c.run());

    // With the changes thrown away, there is nothing left to look after.
    e.discard(&c.id).await.unwrap();
    std::fs::remove_file(&fail).unwrap();
    let state = || (sh(&c.t.repo, "git --git-dir ../github.git for-each-ref"), c.log().matches("mutation").count(), c.told("Looking at"));
    let before = state();
    std::fs::write(c.t.repo.join("../gh.d/api-graphql"), comments(&[maya("5", "One more")])).unwrap();
    let r = c.round().await;
    assert!(!r.care && care::set(e, &c.id, true).await.is_err());
    assert_eq!(state(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_round_that_is_cut_off_starts_over_and_a_stopped_one_does_not() {
    let Some(c) = opened("care-cut").await else { return };
    let first = c.tip();
    let slow = [maya("1", "SLEEPY say y instead")];
    c.show("SUCCESS", &slow);
    // Its command, not the one from when it was built.
    let n = tool(&c.run(), "bash").len();
    let works = |r: &Run| r.caring && tool(r, "bash").len() > n;
    care::set(&c.t.engine, &c.id, true).await.unwrap();
    c.t.until(&c.id, "the first round", works).await;
    // As when the app quits in the middle of it. Read before that, as this engine lives on and notes that it ended.
    let saved = c.t.repo.join("../home/runs").join(format!("{}.json", c.id));
    let mut r: Value = serde_json::from_str(&std::fs::read_to_string(&saved).unwrap()).unwrap();
    c.t.engine.kill_all();
    c.t.done(&c.id).await;
    r["status"] = json!("running");
    std::fs::write(&saved, r.to_string()).unwrap();
    let engine = Engine::new(c.t.engine.paths.home.clone(), Arc::new(|_, _| {}));
    let c = C { t: T { engine, repo: c.t.repo.clone() }, id: c.id.clone() };
    assert!(c.run().status == Status::Done && c.run().care && !c.run().caring && c.told("looks at the pull request again") == 1, "{:#?}", c.run());
    assert!(c.run().unsent.is_empty() && c.run().asked.is_empty());

    // It takes the comment up again. This time the user stops it.
    c.t.engine.refresh_prs().await;
    let n = tool(&c.run(), "bash").len();
    c.t.until(&c.id, "the second round", |r| r.caring && tool(r, "bash").len() > n).await;
    c.t.engine.stop(&c.id);
    let r = c.round().await;
    assert!(r.status == Status::Stopped && r.auto_held && r.asked.is_empty(), "{r:#?}");
    c.round().await;
    assert_eq!((c.tip(), c.run().status), (first.clone(), Status::Stopped));

    // Turned on again, it is done after all.
    c.show("SUCCESS", &[maya("1", "Say y instead")]);
    care::set(&c.t.engine, &c.id, true).await.unwrap();
    c.t.until(&c.id, "the answer", |r| r.messages.iter().any(|m| m.text.starts_with("Answered 1"))).await;
    assert_ne!(c.tip(), first);
}

#[tokio::test(flavor = "multi_thread")]
async fn it_merges_only_when_no_reviewer_waits() {
    let Some(c) = opened("care-merge").await else { return };
    let e = &c.t.engine;
    let ws = c.run().workspace;
    let mut cfg = e.config();
    let own = cfg.workspaces.entry(ws).or_default();
    (own.auto_merge, own.look_after) = (true, true);
    e.save_config(cfg).unwrap();
    care::set(e, &c.id, true).await.unwrap();
    c.round().await;
    assert!(!c.log().contains("pr merge"), "merging is Autopilot's");
    let now = chrono::Utc::now().to_rfc3339();
    c.show("SUCCESS", &[thread("T1", &[said("m1", "maya", "MEMBER", &now, "Wait")])]);
    e.set_access(&c.id, true, false).await.unwrap();
    c.round().await;
    assert!(!c.log().contains("pr merge"), "someone is still writing");
    c.show("SUCCESS", &[maya("1", "Wait")]);
    let r = c.round().await;
    assert!(!c.log().contains("pr merge") && r.care_rounds == 1);
    // Answered, but the reviewer has not resolved it.
    c.show("SUCCESS", &[thread("T1", &[said("m1", "maya", "MEMBER", OLD, "Wait"), said("u1", "sam", "OWNER", OLD, "Done")])]);
    c.round().await;
    assert!(!c.log().contains("pr merge") && c.watch() == (false, "Waits for reviewers to resolve 1 comment.".into()), "{:?}", c.watch());
    c.show("SUCCESS", &[]);
    c.round().await;
    assert!(c.log().contains("pr merge") && c.run().pr.unwrap().state == "MERGED");

    // The project's setting turns it on for what is opened from now on.
    let id = c.t.start("BUILD it", "code").await;
    c.t.done(&id).await;
    let next = C { t: T { engine: e.clone(), repo: c.t.repo.clone() }, id };
    assert!(!next.run().care);
    next.publish().await;
    assert!(next.run().care);
}

#[tokio::test(flavor = "multi_thread")]
async fn it_goes_on_after_trouble_and_says_what_it_waits_for() {
    let Some(c) = opened("care-trouble").await else { return };
    let e = &c.t.engine;
    care::set(e, &c.id, true).await.unwrap();
    c.round().await;
    assert_eq!(c.watch(), (false, "Nothing to do. You can merge it.".into()));

    // GitHub can't be reached, and then it can.
    let fail = c.t.repo.join("../gh.d/pr-view.fail");
    std::fs::write(&fail, "no network").unwrap();
    c.round().await;
    assert!(c.watch().0 && c.watch().1.contains("no network") && c.run().follows(), "{:?}", c.watch());
    std::fs::remove_file(&fail).unwrap();

    // Commits it can't fetch right now are no reason to stop for good.
    let branch = c.run().branch.unwrap();
    sh(&c.t.repo, &format!("git clone -q ../github.git ../else && cd ../else && git config user.email a@b && git config user.name a && git checkout -q {branch} && echo x > other.txt && git add -A && git commit -qm other && git push -q origin {branch}"));
    c.show("SUCCESS", &[maya("1", "Say y instead")]);
    sh(&c.t.repo, "mv ../github.git ../away.git");
    let r = c.round().await;
    assert!(r.follows() && c.watch().0 && c.watch().1.contains("could not be fetched"), "{:?}", c.watch());
    sh(&c.t.repo, "mv ../away.git ../github.git");

    // The model fails. It tries again later by itself, and starts over with the comment.
    c.show("SUCCESS", &[maya("1", "BROKEN say y instead")]);
    let r = c.round().await;
    assert!(r.follows() && r.status == Status::Done && r.care_fails == 1 && r.care_seen.is_empty(), "{r:#?}");
    c.round().await;
    assert!(c.watch().0 && c.watch().1.contains("tries again in 5 min") && c.told("Looking at") == 1, "{:?}", c.watch());
    // The user's own message goes through, so the wait is over.
    e.send(&c.id, "Hello").unwrap();
    c.t.done(&c.id).await;
    assert_eq!((c.run().care_fails, c.run().care_after), (0, 0));
    c.show("SUCCESS", &[maya("1", "Say y instead")]);
    c.round().await;
    c.t.until(&c.id, "the answer", |r| r.messages.iter().any(|m| m.text.starts_with("Answered 1"))).await;

    // Someone only says thanks. There is nothing to answer, and it is not asked again.
    let answers = || c.log().matches("addPullRequestReviewThreadReply").count();
    let before = answers();
    c.show("SUCCESS", &[thread("T1", &[said("m1", "maya", "MEMBER", OLD, "Say y"), said("u1", "sam", "OWNER", OLD, "Done"), said("m9", "maya", "MEMBER", OLD, "Thanks")])]);
    let looks = c.told("Looking at");
    c.round().await;
    let r = c.round().await;
    assert!(r.follows() && answers() == before && c.told("Looking at") == looks + 1, "{r:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn checks_it_cannot_fix_do_not_keep_it_from_reviewers() {
    let Some(c) = opened("care-checks").await else { return };
    care::set(&c.t.engine, &c.id, true).await.unwrap();
    for _ in 0..6 {
        c.show("FAILURE", &[]);
        c.round().await;
    }
    assert!(c.run().follows() && c.watch().0 && c.watch().1.contains("still fail after 3"), "{:?}", c.watch());
    assert_eq!(c.told("still fail after 3"), 1, "it says so once");
    c.show("FAILURE", &[maya("1", "Say y instead")]);
    c.round().await;
    assert_eq!(c.told("Answered 1"), 1);

    // It found nothing to change. Then someone else pushes, and that fails too: it goes on from there.
    c.show("SUCCESS", &[]);
    c.round().await;
    let mine = c.run().published_sha;
    let saved = c.t.repo.join("../home/runs").join(format!("{}.json", c.id));
    let mut r: Value = serde_json::from_str(&std::fs::read_to_string(&saved).unwrap()).unwrap();
    r["autoSha"] = json!(mine);
    std::fs::write(&saved, r.to_string()).unwrap();
    let engine = Engine::new(c.t.engine.paths.home.clone(), Arc::new(|_, _| {}));
    let c = C { t: T { engine, repo: c.t.repo.clone() }, id: c.id.clone() };
    c.show("FAILURE", &[]);
    c.round().await;
    assert!(c.watch().0 && c.watch().1.contains("found nothing to change"), "{:?}", c.watch());
    let branch = c.run().branch.unwrap();
    sh(&c.t.repo, &format!("git clone -q ../github.git ../else && cd ../else && git config user.email a@b && git config user.name a && git checkout -q {branch} && echo x > other.txt && git add -A && git commit -qm other && git push -q origin {branch}"));
    c.show("FAILURE", &[]);
    // The user can ask to look at the same moment.
    let e = &c.t.engine;
    tokio::join!(e.refresh_pr(&c.id), e.refresh_pr(&c.id), e.refresh_pr(&c.id));
    let r = c.round().await;
    assert!(r.follows() && c.told("Took over") == 1 && r.worktree.is_some_and(|w| Path::new(&w).join("other.txt").exists()), "{:#?}", c.run());

    // Closed on GitHub: nothing to merge or look after, even at the look that finds out.
    let mut cfg = c.t.engine.config();
    cfg.workspaces.entry(c.run().workspace).or_default().auto_merge = true;
    c.t.engine.save_config(cfg).unwrap();
    c.t.engine.set_access(&c.id, true, false).await.unwrap();
    let v = json!({ "url": URL, "number": 7, "state": "CLOSED", "isDraft": false, "reviewDecision": "APPROVED", "headRefOid": c.tip(), "statusCheckRollup": [{ "name": "test", "conclusion": "SUCCESS" }] });
    std::fs::write(c.t.repo.join("../gh.d/pr-view"), v.to_string()).unwrap();
    let r = c.round().await;
    assert!(!c.log().contains("pr merge") && !r.auto_held && r.pr.unwrap().state == "CLOSED");
}

#[tokio::test(flavor = "multi_thread")]
async fn conflicts_are_settled_and_pushed_as_a_merge() {
    let Some(c) = opened("care-conflict").await else { return };
    let first = c.tip();
    let main = c.main_moves();
    c.round().await;
    assert_eq!(c.tip(), first, "nobody asked for it");

    care::set(&c.t.engine, &c.id, true).await.unwrap();
    c.t.until(&c.id, "the merge", |r| r.messages.iter().any(|m| m.text.starts_with("Pushed updates"))).await;
    let r = c.round().await;
    let tip = c.tip();
    // Both sides are its parents, so nobody loses a commit and nothing is forced.
    assert_eq!(c.at(&tip, " -s --format=%P"), format!("{first} {main}"), "{r:#?}");
    assert_eq!((c.at(&tip, ":hello.txt"), c.at(&tip, ":src/auth/login.ts")), ("hello and theirs".into(), "x".into()));
    // It had to settle marks, and a sensitive file that came from main is no reason to stop.
    let seen = tool(&r, "bash").last().unwrap().output.clone().unwrap();
    assert!(seen.contains("<<<<<<<") && seen.contains("theirs"), "{seen}");
    assert!(r.status == Status::Done && !r.auto_held && r.join.is_none(), "{r:#?}");
    // What the task shows is what the pull request adds, without the news from main.
    let files = c.t.engine.changes(&c.id, true).await.unwrap().files;
    assert_eq!(files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["hello.txt"]);

    // GitHub has not looked again yet. There is nothing to settle, so nothing happens.
    c.show("SUCCESS", &[]);
    c.round().await;
    assert_eq!((c.tip(), c.watch()), (tip.clone(), (false, "Waits until GitHub sees that it no longer conflicts.".into())));

    // The next comment goes on from there, with a plain commit.
    std::fs::remove_file(c.t.repo.join("../conflicts")).unwrap();
    c.show("SUCCESS", &[maya("1", "Say y instead")]);
    c.round().await;
    assert_eq!(c.at(&c.tip(), " -s --format=%P"), tip);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_conflict_that_is_not_settled_never_goes_out() {
    let Some(c) = opened("care-conflict-left").await else { return };
    let first = c.tip();
    let main = c.main_moves();
    c.note("LEAVE it");
    care::set(&c.t.engine, &c.id, true).await.unwrap();
    c.t.until(&c.id, "the stop", |r| r.auto_held).await;
    let r = c.round().await;
    assert!(c.watch().1.contains("still conflicts in hello.txt") && c.tip() == first && r.join.is_some(), "{r:#?}");

    // Not by the user's hand either.
    let tree = c.t.engine.changes(&c.id, true).await.unwrap().tree;
    let sent = c.t.engine.publish(PublishRequest { run_id: c.id.clone(), tree, title: "Merge".into(), ..Default::default() }).await;
    assert!(sent.is_err_and(|e| e.contains("still conflicts")) && c.tip() == first);

    // The user has it go on. It still is the same merge.
    c.t.engine.send(&c.id, "The files have conflicts, settle them").unwrap();
    c.t.done(&c.id).await;
    c.publish().await;
    assert_eq!(c.at(&c.tip(), " -s --format=%P"), format!("{first} {main}"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_merge_that_is_cut_off_is_taken_up_again() {
    let Some(c) = opened("care-conflict-cut").await else { return };
    let first = c.tip();
    let main = c.main_moves();
    c.note("SLEEPY");
    let n = tool(&c.run(), "bash").len();
    care::set(&c.t.engine, &c.id, true).await.unwrap();
    c.t.until(&c.id, "the first round", |r| r.caring && tool(r, "bash").len() > n).await;
    let saved = c.t.repo.join("../home/runs").join(format!("{}.json", c.id));
    let mut r: Value = serde_json::from_str(&std::fs::read_to_string(&saved).unwrap()).unwrap();
    c.t.engine.kill_all();
    c.t.done(&c.id).await;
    // This one is still here, unlike one that was closed. What it saves last must not come after what follows.
    c.t.until(&c.id, "the last word", |r| r.watch.as_ref().is_some_and(|w| w.text.contains("tries again"))).await;
    r["status"] = json!("running");
    std::fs::write(&saved, r.to_string()).unwrap();
    let engine = Engine::new(c.t.engine.paths.home.clone(), Arc::new(|_, _| {}));
    let c = C { t: T { engine, repo: c.t.repo.clone() }, id: c.id.clone() };
    assert!(c.run().join.is_some() && c.run().unsent.is_empty(), "{:#?}", c.run());
    // Comments wait, as its copy is in the middle of a merge.
    c.note("Take care");
    c.show("NONE", &[maya("1", "Say y instead")]);
    let r = c.round().await;
    assert_eq!(c.at(&c.tip(), " -s --format=%P"), format!("{first} {main}"), "{r:#?}");
    assert_eq!((c.told("Tota is settling that"), c.told("Looking at")), (2, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_merge_that_leaves_nothing_of_the_pull_request_waits_for_the_user() {
    let Some(c) = opened("care-conflict-empty").await else { return };
    let first = c.tip();
    c.main_moves();
    c.note("KEEP THEIRS");
    care::set(&c.t.engine, &c.id, true).await.unwrap();
    c.t.until(&c.id, "the stop", |r| r.auto_held).await;
    let r = c.round().await;
    assert!(c.watch().1.contains("You may want to close it") && c.tip() == first, "{r:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn conflicts_on_the_users_own_pull_request_are_settled_before_anything_was_pushed() {
    let Some(c) = opened("care-conflict-onto").await else { return };
    let (first, branch) = (c.tip(), c.run().branch.unwrap());
    let main = c.main_moves();
    let id = c.t.start_with("HELLO there", "code", |r| {
        r.onto = Some(tota_lib::store::Onto { branch, sha: first.clone(), checks: "none".into() });
        r.source = Some(tota_lib::store::Source::pull(URL.into(), 7));
    }).await;
    let r = c.t.done(&id).await;
    assert!(r.status == Status::Done && r.published_sha.is_none(), "{r:#?}");
    care::set(&c.t.engine, &id, true).await.unwrap();
    c.t.until(&id, "the merge", |r| r.messages.iter().any(|m| m.text.starts_with("Pushed updates"))).await;
    assert_eq!(c.at(&c.tip(), " -s --format=%P"), format!("{first} {main}"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_commit_that_arrives_during_a_merge_becomes_part_of_it() {
    let Some(c) = opened("care-conflict-late").await else { return };
    let main = c.main_moves();
    c.note("LEAVE it");
    care::set(&c.t.engine, &c.id, true).await.unwrap();
    c.t.until(&c.id, "the stop", |r| r.auto_held).await;
    c.round().await;
    // Someone pushes to the pull request, which would make a push of the old merge fail for good.
    let branch = c.run().branch.unwrap();
    sh(&c.t.repo, &format!("cd ../else && git fetch -q && git checkout -q {branch} && echo late > late.txt && git add -A && git commit -qm late && git push -q origin {branch}"));
    let late = c.tip();
    c.show("NONE", &[]);
    c.note("Take care");
    care::set(&c.t.engine, &c.id, true).await.unwrap();
    c.t.until(&c.id, "the merge", |r| r.messages.iter().any(|m| m.text.starts_with("Pushed updates"))).await;
    let tip = c.tip();
    assert_eq!(c.at(&tip, " -s --format=%P"), format!("{late} {main}"));
    assert_eq!((c.at(&tip, ":late.txt"), c.at(&tip, ":hello.txt"), c.at(&tip, ":auto.txt")), ("late".into(), "hello and theirs".into(), "half".into()), "what was there before is kept");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_push_that_comes_too_late_is_made_up_for_without_the_user() {
    let Some(c) = opened("care-conflict-race").await else { return };
    let main = c.main_moves();
    c.note("SLOWLY");
    let branch = c.run().branch.unwrap();
    let n = tool(&c.run(), "bash").len();
    care::set(&c.t.engine, &c.id, true).await.unwrap();
    c.t.until(&c.id, "the merge", |r| r.caring && tool(r, "bash").len() > n).await;
    sh(&c.t.repo, &format!("cd ../else && git fetch -q && git checkout -q {branch} && echo late > late.txt && git add -A && git commit -qm late && git push -q origin {branch}"));
    let late = c.tip();
    c.t.until(&c.id, "the refusal", |r| r.messages.iter().any(|m| m.text.starts_with("Someone pushed to the pull request meanwhile"))).await;
    // The round ends a moment after that. The app looks again minutes later.
    c.t.until(&c.id, "the end of the round", |r| !r.caring && !c.t.engine.held(&c.id)).await;
    // While the remote can't be asked, no round is spent on a push that would fail again.
    let rounds = c.run().care_rounds;
    sh(&c.t.repo, "mv ../github.git ../away.git");
    c.t.engine.refresh_prs().await;
    let r = c.run();
    sh(&c.t.repo, "mv ../away.git ../github.git");
    assert!(!r.active() && r.care_rounds == rounds && c.watch().1.contains("could not be fetched"), "{r:#?}");

    c.show("NONE", &[]);
    c.note("Take care");
    let r = c.round().await;
    assert!(!r.auto_held && r.join.is_none(), "{r:#?}");
    let tip = c.tip();
    assert_eq!(c.at(&tip, " -s --format=%P"), format!("{late} {main}"));
    assert_eq!((c.at(&tip, ":late.txt"), c.at(&tip, ":hello.txt")), ("late".into(), "hello and theirs".into()));
}
