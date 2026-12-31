//! The steps of a task: tests, the second agent's review, and going back.

use super::*;
use std::collections::HashMap;
use tota_lib::flow::{Flow, Next, State};
use tota_lib::workflow::{Review, Workflow};
use tota_lib::howto;

/// How many reviews each scenario had.
static REVIEWS: Mutex<Option<HashMap<String, usize>>> = Mutex::new(None);

/// A scenario is in the task itself: what the agent does in each turn, and each reviewer.
pub fn order(messages: &[Value]) -> Option<Value> {
    let text = |m: &Value| match &m["content"] {
        Value::String(s) => s.clone(),
        v => v.as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect(),
    };
    let users: Vec<(usize, String)> = messages.iter().enumerate().filter(|(_, m)| m["role"] == "user").map(|(i, m)| (i, text(m))).collect();
    let first = &users.first()?.1;
    let plan = first.split("FLOW ").nth(1)?.lines().next()?;
    let plan: Value = serde_json::from_str(plan).unwrap();
    let step = messages[users.last()?.0..].iter().filter(|m| m["role"] == "assistant").count();
    let turn = if first.starts_with("Check this change.") {
        let mut all = REVIEWS.lock().unwrap();
        let n = all.get_or_insert_default().entry(plan["name"].as_str().unwrap().into()).or_default();
        *n += (step == 0) as usize;
        &plan["review"][*n - 1]
    } else {
        &plan["work"][users.len() - 1]
    };
    let call = turn.get(step).cloned();
    Some(call.map_or_else(|| say("Done for now."), |c| call_of(&c)))
}

fn call_of(c: &Value) -> Value {
    call(c[0].as_str().unwrap(), c[1].clone())
}

fn reviews(name: &str) -> usize {
    REVIEWS.lock().unwrap().as_ref().and_then(|a| a.get(name).copied()).unwrap_or(0)
}

fn flow(name: &str, work: Value, review: Value) -> String {
    format!("FLOW {}", json!({ "name": name, "work": work, "review": review }))
}
fn plan() -> Value {
    json!(["submit_plan", { "plan": "1. Write it", "doneWhen": ["a.txt says good", "Nothing else changed"] }])
}
fn write(path: &str, content: &str) -> Value {
    json!(["write", { "path": path, "content": content }])
}
fn bash(command: &str) -> Value {
    json!(["bash", { "command": command }])
}
fn evidence() -> Value {
    json!(["submit_evidence", { "summary": "Wrote it", "verification": "Read it", "prTitle": "Write a" }])
}
fn fine() -> Value {
    json!([["submit_verdict", { "summary": "Tried it.", "points": [{ "number": 1, "met": "yes", "proof": "Read a.txt" }, { "number": 2, "met": "yes", "proof": "Looked" }], "findings": [] }]])
}
fn wrong(title: &str, again: bool) -> Value {
    json!([["submit_verdict", { "summary": "Tried it.", "points": [{ "number": 1, "met": "no", "proof": "It says bad" }], "findings": [{ "severity": "critical", "title": title, "file": "a.txt", "line": 1, "detail": "It is wrong.", "fix": "Write good.", "again": again }] }]])
}

fn state(r: &Run, step: &str) -> State {
    r.flow.as_ref().unwrap().state(step).unwrap()
}
fn marks(r: &Run) -> Vec<(&str, State)> {
    r.messages.iter().filter_map(|m| m.step.as_ref()).map(|s| (s.id.as_str(), s.state)).collect()
}

impl T {
    async fn flows(&self, prompt: &str, f: impl FnOnce(&mut StartRequest)) -> String {
        self.start_with(prompt, "code", |r| {
            r.flow = "feature".into();
            f(r)
        })
        .await
    }
    async fn checks_with(&self, command: &str) {
        howto::edit(&self.engine, &self.place().await, &json!({ "check": command })).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_reviewer_finds_goes_back_until_it_is_right() {
    let Some(t) = setup("flow-back") else { return };
    let work = json!([[write("a.txt", "early"), plan(), write("a.txt", "bad\n"), evidence()], [write("a.txt", "good\n"), evidence()], []]);
    let id = t.flows(&flow("back", work, json!([wrong("It says bad", false), fine()])), |_| {}).await;
    let r = t.done(&id).await;
    let f = r.flow.as_ref().unwrap();
    assert_eq!((r.status, f.round, reviews("back")), (Status::Review, 1, 2), "{r:#?}");
    // Nothing is written before it is said what has to be true.
    assert_eq!(tool(&r, "write")[0].ok, Some(false));
    assert!(f.goals.iter().all(|g| g.met == "yes" && !g.proof.is_empty()), "{f:#?}");
    let c = t.engine.changes(&id, false).await.unwrap();
    assert_eq!((f.passed.as_str(), f.held.as_str()), (c.tree.as_str(), ""));
    for (step, want) in [("plan", State::Done), ("code", State::Done), ("test", State::Skipped), ("review", State::Done), ("fix", State::Done), ("pr", State::Now)] {
        assert_eq!(state(&r, step), want, "{step} {f:#?}");
    }
    assert_eq!(marks(&r).iter().filter(|m| m.0 == "review").map(|m| m.1).collect::<Vec<_>>(), [State::Now, State::Failed, State::Now, State::Done]);
    // The two agents don't share a conversation, and one can tell them apart.
    assert!(tool(&r, "submit_verdict").iter().all(|m| m.reviewer) && tool(&r, "write").iter().all(|m| !m.reviewer));

    // A question changes nothing, so nothing is reviewed again.
    t.engine.send(&id, "And why?").unwrap();
    let r = t.done(&id).await;
    assert_eq!((reviews("back"), state(&r, "pr"), state(&r, "code"), r.status), (2, State::Now, State::Done, Status::Review), "{r:#?}");
}

/// Many projects have a test that fails for a reason of its own. The agent rightly leaves it, and the user can go on.
#[tokio::test(flavor = "multi_thread")]
async fn the_user_can_let_a_failure_by_that_is_not_about_the_change() {
    let Some(t) = setup("flow-let-by") else { return };
    t.checks_with("cat lost.txt").await;
    let see = || bash("cat lost.txt");
    let work = json!([[plan(), write("a.txt", "good\n"), see()], [], [write("b.txt", "more\n"), see()], [write("c.txt", "x\n"), bash("cat gone.txt")], []]);
    let id = t.flows(&flow("let-by", work, json!([fine(), fine()])), |_| {}).await;
    let r = t.done(&id).await;
    let f = r.flow.as_ref().unwrap();
    assert!(f.can_let_by() && f.passed.is_empty() && reviews("let-by") == 0, "{r:#?}");
    let turns = r.messages.iter().filter(|m| m.role == "assistant" && !m.reviewer).count();

    // Two clicks start one review, and the agent is not asked again.
    let both = [t.engine.skip(&id), t.engine.skip(&id)];
    assert!(both[0].is_ok(), "{both:?}");
    let r = t.done(&id).await;
    let f = r.flow.as_ref().unwrap();
    assert_eq!((state(&r, "test"), state(&r, "review"), state(&r, "pr"), reviews("let-by")), (State::Skipped, State::Done, State::Now, 1), "{r:#?}");
    assert!(!f.passed.is_empty() && f.held.is_empty() && !f.can_let_by(), "{r:#?}");
    assert_eq!(r.messages.iter().filter(|m| m.role == "assistant" && !m.reviewer).count(), turns, "{r:#?}");
    assert!(t.engine.skip(&id).is_err());

    // The same failure doesn't stop later changes either. They are still reviewed.
    t.engine.send(&id, "And b").unwrap();
    let r = t.done(&id).await;
    assert_eq!((state(&r, "test"), state(&r, "pr"), reviews("let-by")), (State::Skipped, State::Now, 2), "{r:#?}");
    // Another one does.
    t.checks_with("cat gone.txt").await;
    t.engine.send(&id, "And c").unwrap();
    let r = t.done(&id).await;
    assert_ne!(state(&r, "test"), State::Skipped, "{r:#?}");
}

/// Letting one command by is not letting the others by, and a failure without a word is one too.
#[tokio::test(flavor = "multi_thread")]
async fn letting_one_failure_by_leaves_the_other_checks() {
    let Some(t) = setup("flow-let-one") else { return };
    // Shows the bug until the end, without a word.
    let shows = "test -f fixed.txt";
    t.checks_with("cat other.txt").await;
    let show = || json!(["show_bug", { "command": shows }]);
    let work = json!([
        [plan(), bash(shows), show(), write("other.txt", "x\n"), write("a.txt", "x\n"), bash("cat other.txt"), bash(shows)],
        [],
        [write("b.txt", "x\n"), bash("cat other.txt"), bash(shows)],
        [bash("rm other.txt"), write("c.txt", "x\n"), bash("cat other.txt"), bash(shows)],
        [],
    ]);
    let id = t.flows(&flow("let-one", work, json!([fine(), fine(), fine()])), |r| r.flow = "bug".into()).await;
    let r = t.done(&id).await;
    assert!(r.flow.as_ref().unwrap().can_let_by(), "{r:#?}");
    t.engine.skip(&id).unwrap();
    let r = t.done(&id).await;
    assert_eq!((state(&r, "test"), state(&r, "pr"), reviews("let-one")), (State::Skipped, State::Now, 1), "{r:#?}");
    t.engine.send(&id, "And b").unwrap();
    let r = t.done(&id).await;
    assert_eq!((state(&r, "test"), state(&r, "pr"), reviews("let-one")), (State::Skipped, State::Now, 2), "{r:#?}");
    // The project's check breaks. That one was never let by.
    t.engine.send(&id, "And c").unwrap();
    let r = t.done(&id).await;
    let f = r.flow.as_ref().unwrap();
    assert!(f.can_let_by() && f.failing == "cat other.txt" && reviews("let-one") == 2, "{r:#?}");
    // Nothing brings a discarded task back.
    t.engine.discard(&id).await.unwrap();
    assert!(t.engine.skip(&id).is_err());
    assert!(!t.engine.get_run(&id).unwrap().active());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failing_check_goes_back_before_anyone_reviews() {
    let Some(t) = setup("flow-check") else { return };
    t.checks_with("cat good.txt").await;
    let work = json!([[plan(), write("bad.txt", "x\n"), bash("cat good.txt")], [write("good.txt", "x\n"), bash("cat good.txt")]]);
    let id = t.flows(&flow("check", work, json!([fine()])), |_| {}).await;
    let r = t.done(&id).await;
    assert_eq!((r.status, state(&r, "test"), state(&r, "review"), reviews("check")), (Status::Review, State::Done, State::Done, 1), "{r:#?}");
    assert_eq!(marks(&r).iter().map(|m| m.1).collect::<Vec<_>>(), [State::Done, State::Failed, State::Done, State::Now, State::Done], "{r:#?}");
    // Where the sandbox holds it, Tota runs the check itself.
    assert_eq!(tool(&r, "check").len(), if cfg!(target_os = "macos") { 2 } else { 0 });

    // Each command of a task that goes by others' words is the user's to allow. So Tota runs none, but wants to have seen it.
    let work = json!([[plan(), write("good.txt", "x\n")], [bash("cat good.txt")]]);
    let id = t.flows(&flow("check-outside", work, json!([fine()])), |r| r.untrusted = true).await;
    t.gate(&id, "command", json!({ "approved": true })).await;
    let r = t.done(&id).await;
    assert_eq!((tool(&r, "check").len(), state(&r, "test"), reviews("check-outside")), (0, State::Done, 1), "{r:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn it_asks_the_user_instead_of_going_in_circles() {
    let Some(t) = setup("flow-stuck") else { return };
    // The agent does not agree, and changes nothing.
    let work = json!([[plan(), write("a.txt", "bad\n")], [], [write("a.txt", "good\n")]]);
    let id = t.flows(&flow("stuck", work, json!([wrong("Bad", false), fine()])), |_| {}).await;
    let r = t.done(&id).await;
    let f = r.flow.as_ref().unwrap();
    assert!(f.held.contains("changed nothing") && f.passed.is_empty() && r.status == Status::Review && reviews("stuck") == 1, "{r:#?}");
    // It goes on with what the user says.
    t.engine.send(&id, "Do it").unwrap();
    let r = t.done(&id).await;
    let f = r.flow.as_ref().unwrap();
    assert!(f.held.is_empty() && !f.passed.is_empty() && reviews("stuck") == 2, "{r:#?}");

    // Still there after a fix.
    let work = json!([[plan(), write("a.txt", "bad\n")], [write("a.txt", "worse\n")]]);
    let id = t.flows(&flow("again", work, json!([wrong("Bad", false), wrong("Bad in other words", true)])), |_| {}).await;
    let r = t.done(&id).await;
    assert!(r.flow.as_ref().unwrap().held.contains("still there"), "{r:#?}");

    // No result is not a good result.
    let id = t.flows(&flow("silent", json!([[plan(), write("a.txt", "x\n")]]), json!([[]])), |_| {}).await;
    let r = t.done(&id).await;
    assert!(r.flow.as_ref().unwrap().held.contains("without a result") && r.flow.as_ref().unwrap().passed.is_empty(), "{r:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn autopilot_opens_only_what_has_passed() {
    let Some(t) = setup("flow-auto") else { return };
    sh(&t.repo, "git init -q --bare ../remote.git && git remote add origin \"$PWD/../remote.git\" && git push -q origin main");
    let auto = |r: &mut StartRequest| r.autopilot = true;
    let work = json!([[plan(), write("a.txt", "bad\n"), evidence()], [write("a.txt", "good\n"), evidence()]]);
    let id = t.flows(&flow("auto", work, json!([wrong("Bad", false), fine()])), auto).await;
    let r = t.until(&id, "pull request", |r| r.outcome.is_some()).await;
    assert_eq!((r.outcome.as_deref(), reviews("auto")), (Some("pr"), 2), "{r:#?}");
    let log = sh(&t.repo, &format!("git log -1 --format=%B {}", r.published_sha.as_ref().unwrap()));
    assert!(log.contains("Checked by a second agent") && log.contains("✅ a.txt says good. Read a.txt"), "{log}");

    let work = json!([[plan(), write("b.txt", "bad\n"), evidence()], []]);
    let id = t.flows(&flow("auto-stuck", work, json!([wrong("Bad", false)])), auto).await;
    let r = t.until(&id, "handing back", |r| r.auto_held).await;
    assert!(r.outcome.is_none() && r.auto_held && r.published_sha.is_none(), "{r:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bug_is_shown_before_it_is_fixed() {
    let Some(t) = setup("flow-bug") else { return };
    let show = |c: &str| json!(["show_bug", { "command": c }]);
    let work = json!([
        [plan(), show("cat good.txt"), bash("cat base.txt"), show("cat base.txt"), bash("no-such-program"), show("no-such-program"), bash("cat good.txt"), show("cat good.txt"), write("good.txt", "x\n")],
        [bash("cat good.txt")],
    ]);
    let id = t.flows(&flow("bug", work, json!([fine()])), |r| r.flow = "bug".into()).await;
    let r = t.done(&id).await;
    assert_eq!(tool(&r, "show_bug").iter().map(|m| m.ok.unwrap()).collect::<Vec<_>>(), [false, false, false, true], "{r:#?}");
    // It was fixed, but nobody had seen that until the agent ran the test again.
    assert_eq!((state(&r, "reproduce"), state(&r, "test"), state(&r, "review"), state(&r, "pr")), (State::Done, State::Done, State::Done, State::Now), "{r:#?}");
    assert_eq!(r.messages.iter().filter(|m| m.role == "assistant" && !m.reviewer).count(), 2, "{r:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pull_request_the_user_asks_for_waits_for_the_review() {
    let Some(t) = setup("flow-pr") else { return };
    sh(&t.repo, "git init -q --bare ../remote.git && git remote add origin \"$PWD/../remote.git\" && git push -q origin main");
    let open = json!(["open_pull_request", { "title": "Add a", "body": "Why" }]);
    let work = json!([[plan(), write("a.txt", "good\n"), open], [open]]);
    let id = t.flows(&flow("pr", work, json!([fine()])), |_| {}).await;
    t.gate(&id, "pr", json!({ "approved": true })).await;
    let r = t.done(&id).await;
    assert_eq!(tool(&r, "open_pull_request").iter().map(|m| m.ok.unwrap()).collect::<Vec<_>>(), [false, true], "{r:#?}");
    assert_eq!((r.outcome.as_deref(), reviews("pr")), (Some("pr"), 1), "{r:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_reviewer_changes_nothing() {
    let Some(t) = setup("flow-hands-off") else { return };
    let mut busy = vec![write("a.txt", "mine\n"), bash("echo mine > a.txt; echo new > left.txt; rm base.txt")];
    busy.extend(fine().as_array().unwrap().clone());
    let id = t.flows(&flow("hands", json!([[plan(), write("a.txt", "good\n")]]), json!([busy])), |_| {}).await;
    let r = t.done(&id).await;
    let wt = PathBuf::from(r.worktree.as_ref().unwrap());
    let read = |f: &str| std::fs::read_to_string(wt.join(f)).unwrap().trim().to_string();
    assert_eq!((read("a.txt").as_str(), read("base.txt").as_str(), wt.join("left.txt").exists()), ("good", "base", false), "{r:#?}");
    let c = t.engine.changes(&id, false).await.unwrap();
    assert_eq!((c.files.len(), &r.flow.as_ref().unwrap().passed), (1, &c.tree));
    // It could have been the user, so it is kept.
    let kept = std::fs::read_dir(t.engine.paths.shots(&id)).unwrap().flatten().find(|f| f.path().extension().is_some_and(|e| e == "patch")).unwrap();
    assert!(std::fs::read_to_string(kept.path()).unwrap().contains("+new"));
}

#[tokio::test(flavor = "multi_thread")]
async fn text_goes_through_without_a_review() {
    let Some(t) = setup("flow-text") else { return };
    let id = t.flows(&flow("text", json!([[plan(), write("docs/a.md", "good\n")]]), json!([])), |_| {}).await;
    let r = t.done(&id).await;
    assert_eq!((state(&r, "review"), reviews("text"), r.flow.as_ref().unwrap().passed.is_empty()), (State::Skipped, 0, false), "{r:#?}");
    // Just a question has no steps to go through.
    let id = t.flows(&flow("none", json!([[]]), json!([])), |_| {}).await;
    let r = t.done(&id).await;
    assert_eq!((r.status, state(&r, "review"), reviews("none")), (Status::Done, State::Todo, 0), "{r:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_user_can_step_in_during_the_review() {
    let Some(t) = setup("flow-step-in") else { return };
    let slow = json!([bash("sleep 60")]);
    let reviewing = |r: &Run| r.messages.iter().any(|m| m.reviewer && m.tool.as_deref() == Some("bash") && m.ok.is_none());
    // A message is for the agent that made the change. Then it is reviewed anew.
    let work = json!([[plan(), write("a.txt", "bad\n")], [write("a.txt", "good\n")]]);
    let id = t.flows(&flow("message", work, json!([slow, fine()])), |_| {}).await;
    t.until(&id, "review", reviewing).await;
    t.engine.send(&id, "Make it good").unwrap();
    let r = t.done(&id).await;
    assert_eq!((reviews("message"), r.flow.as_ref().unwrap().passed.is_empty(), tool(&r, "write").len()), (2, false, 2), "{r:#?}");

    // Not waiting for it.
    let id = t.flows(&flow("skip", json!([[plan(), write("b.txt", "x\n")]]), json!([slow])), |_| {}).await;
    assert!(t.engine.skip(&id).is_err());
    t.until(&id, "review", reviewing).await;
    t.engine.skip(&id).unwrap();
    let r = t.done(&id).await;
    assert_eq!((state(&r, "review"), state(&r, "pr"), r.status), (State::Skipped, State::Now, Status::Review), "{r:#?}");
    assert!(t.engine.skip(&id).is_err());

    // Clicked twice, it skips the check alone. The second click is not for the reviewer, and doesn't end the task.
    // Only in the sandbox does Tota run the check itself.
    if cfg!(target_os = "macos") {
        t.checks_with("sleep 60").await;
        let id = t.flows(&flow("twice", json!([[plan(), write("d.txt", "x\n")]]), json!([fine()])), |_| {}).await;
        t.until(&id, "the check", |r| state(r, "test") == State::Now).await;
        (0..3).for_each(|_| drop(t.engine.skip(&id)));
        let r = t.done(&id).await;
        assert_eq!((state(&r, "test"), state(&r, "review"), reviews("twice"), r.status), (State::Skipped, State::Done, 1, Status::Review), "{r:#?}");
        t.checks_with("").await;
    }

    // Stopping it stops the task, and nothing has passed.
    let id = t.flows(&flow("stop", json!([[plan(), write("c.txt", "x\n")]]), json!([slow])), |_| {}).await;
    t.until(&id, "review", reviewing).await;
    t.engine.stop(&id);
    let r = t.done(&id).await;
    assert!(r.status == Status::Stopped && r.flow.as_ref().unwrap().passed.is_empty(), "{r:#?}");
}

// ---- the rules, in every order ----------------------------------------------------

use stateright::{Checker, Model, Property};

/// Any agent, any test, any reviewers and any user, against the real rules, for any workflow.
struct Rules {
    test: bool,
    reviews: u8,
    rounds: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Now {
    files: u8,
    /// tested, reviews, passed, failed, trouble, held, round
    flow: (String, std::collections::BTreeMap<String, String>, String, String, String, String, u32),
    agent: bool,
    messages: u8,
    /// The files that a test, or a reviewer, really said yes to.
    test_said_yes: u32,
    /// For each reviewer.
    reviewer_said_yes: Vec<u32>,
    /// Files something was wrong with, until the user has a word.
    said_no: u32,
    turns: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Does {
    Changes,
    Nothing,
    Good,
    Bad { what: u8, again: bool },
    Moves,
    Writes,
}

const FILES: u8 = 6;

impl Rules {
    fn flow(&self, s: &Now) -> Flow {
        let (tested, reviews, passed, failed, trouble, held, round) = s.flow.clone();
        let by = Workflow { test: self.test, rounds: self.rounds, reviews: (0..self.reviews).map(|n| Review { id: n.to_string(), ..Default::default() }).collect(), ..Default::default() };
        Flow { tested, reviews, passed, failed, trouble, held, round, ..Flow::new(by) }
    }
    fn next(&self, s: &Now) -> Next {
        self.flow(s).next(&s.files.to_string())
    }
}
impl Now {
    fn keep(&mut self, f: Flow) {
        self.flow = (f.tested, f.reviews, f.passed, f.failed, f.trouble, f.held, f.round);
    }
}

impl Model for Rules {
    type State = Now;
    type Action = Does;

    fn init_states(&self) -> Vec<Now> {
        vec![Now { files: 0, flow: Default::default(), agent: true, messages: 0, test_said_yes: 0, reviewer_said_yes: vec![0; self.reviews as usize], said_no: 0, turns: 0 }]
    }

    fn actions(&self, s: &Now, out: &mut Vec<Does>) {
        if s.agent {
            out.push(Does::Nothing);
            if s.files < FILES {
                out.push(Does::Changes);
            }
            return;
        }
        match self.next(s) {
            Next::Test | Next::Review => {
                out.push(Does::Good);
                for what in 0..2 {
                    out.extend([false, true].map(|again| Does::Bad { what, again }));
                }
            }
            Next::Pass | Next::Stuck => out.push(Does::Moves),
            Next::Rest => {}
        }
        if s.messages < 2 {
            out.push(Does::Writes);
        }
    }

    fn next_state(&self, s: &Now, a: Does) -> Option<Now> {
        let mut n = s.clone();
        let mut f = self.flow(s);
        let tree = s.files.to_string();
        match a {
            Does::Changes => (n.files, n.agent) = (s.files + 1, false),
            Does::Nothing => n.agent = false,
            Does::Good if self.next(s) == Next::Test => {
                f.tested = tree;
                n.test_said_yes |= 1 << s.files;
            }
            Does::Good => {
                let who = f.reviewer(&tree).unwrap().id.clone();
                n.reviewer_said_yes[who.parse::<usize>().unwrap()] |= 1 << s.files;
                f.reviews.insert(who, tree);
            }
            Does::Bad { what, again } => {
                n.agent = f.fail(&tree, &what.to_string(), again).is_ok();
                n.turns += n.agent as u8;
                n.said_no |= 1 << s.files;
            }
            Does::Moves if self.next(s) == Next::Stuck => f.held = "nothing changed".into(),
            Does::Moves => f.passed = tree,
            Does::Writes => {
                f.heard();
                (n.agent, n.messages, n.turns, n.said_no) = (true, s.messages + 1, 0, 0);
            }
        }
        n.keep(f);
        Some(n)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("only what was tested and seen by every reviewer passes", |m: &Self, s: &Now| {
                let ok = |yes: u32| s.flow.2.parse::<u8>().map_or(true, |t| yes >> t & 1 == 1);
                (!m.test || ok(s.test_said_yes)) && s.reviewer_said_yes.iter().all(|y| ok(*y))
            }),
            Property::always("nobody is asked again until they say yes", |_, s: &Now| s.flow.2.parse::<u8>().map_or(true, |t| s.said_no >> t & 1 == 0)),
            Property::always("it goes back a few times at most", |m: &Self, s: &Now| s.turns as u32 <= m.rounds),
            Property::always("nothing passes while it waits for the user", |_, s: &Now| s.flow.5.is_empty() || s.flow.2 != s.files.to_string() || s.flow.3 != s.flow.2),
            // With nobody writing, it always ends: passed, or the user is asked.
            Property::eventually("it comes to an end", |m: &Self, s: &Now| !s.agent && m.next(s) == Next::Rest),
            Property::sometimes("something passes, however often it may go back", |m: &Self, s: &Now| (s.flow.6 == m.rounds || !m.test && m.reviews == 0) && s.flow.2 == s.files.to_string()),
        ]
    }
}

#[test]
fn nothing_slips_through_in_any_order() {
    // As Tota brings it, and what the user can make of it.
    for (test, reviews, rounds) in [(true, 1, 3), (true, 2, 2), (false, 2, 1), (false, 1, 4), (true, 0, 3), (false, 0, 3)] {
        let c = Rules { test, reviews, rounds }.checker().threads(4).spawn_bfs().join();
        c.assert_properties();
        assert!(c.unique_state_count() > if test || reviews > 0 { 1_000 } else { 10 }, "{}", c.unique_state_count());
    }
}

/// Bugs that a review of this code found, and what is like them.
#[tokio::test(flavor = "multi_thread")]
async fn a_fix_does_not_count_as_the_bug() {
    let Some(t) = setup("flow-bug-late") else { return };
    std::fs::write(t.repo.join("app.js"), "old\n").unwrap();
    sh(&t.repo, "git add -A && git commit -qm app");
    let bug = |r: &mut StartRequest| r.flow = "bug".into();
    let show = |c: Value| json!(["show_bug", c]);
    // The code is changed already, so what fails now could be the fix.
    let work = json!([[
        plan(), write("app.js", "broken\n"), bash("grep good app.js"), show(json!({ "command": "grep good app.js" })),
        write("app.js", "old\n"), bash("grep good app.js"), show(json!({ "command": "grep good app.js" })), write("app.js", "good\n"), bash("grep good app.js"),
    ]]);
    let id = t.flows(&flow("late", work, json!([fine()])), bug).await;
    let r = t.done(&id).await;
    assert_eq!(tool(&r, "show_bug").iter().map(|m| m.ok.unwrap()).collect::<Vec<_>>(), [false, true], "{r:#?}");
    assert!(!r.flow.as_ref().unwrap().passed.is_empty(), "{r:#?}");

    // Reminded, and still not shown: that is for the user to accept.
    let id = t.flows(&flow("never", json!([[plan(), write("app.js", "good\n")], []]), json!([fine()])), bug).await;
    let r = t.done(&id).await;
    let f = r.flow.as_ref().unwrap();
    assert!(f.passed.is_empty() && f.held.contains("never showed") && reviews("never") == 0, "{r:#?}");
    // A reason will do.
    let id = t.flows(&flow("reason", json!([[plan(), show(json!({ "whyNot": "Only on a phone" })), write("app.js", "good\n")]]), json!([fine()])), bug).await;
    assert!(!t.done(&id).await.flow.unwrap().passed.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn another_problem_is_not_the_same_one() {
    let Some(t) = setup("flow-other") else { return };
    let only = |n: u64| json!([["submit_verdict", { "summary": "Tried it.", "points": [{ "number": 1, "met": if n == 1 { "no" } else { "yes" }, "proof": "p" }, { "number": 2, "met": if n == 2 { "no" } else { "yes" }, "proof": "p" }], "findings": [] }]]);
    // While it is being repaired, nobody is asked for a pull request with what was turned down.
    let open = json!(["open_pull_request", { "title": "Add a", "body": "Why" }]);
    let work = json!([[plan(), write("a.txt", "1\n")], [open, write("a.txt", "2\n")], [write("a.txt", "3\n")], [open]]);
    let id = t.flows(&flow("other", work, json!([only(1), only(2), fine()])), |_| {}).await;
    let r = t.until(&id, "the end", |r| !r.active() || !r.gates.is_empty()).await;
    let f = r.flow.as_ref().unwrap();
    assert!(r.gates.is_empty() && tool(&r, "open_pull_request")[0].ok == Some(false), "{r:#?}");
    assert!((f.round, reviews("other")) == (2, 3) && !f.passed.is_empty(), "{r:#?}");
    // The same one twice is.
    let id = t.flows(&flow("same", json!([[plan(), write("a.txt", "1\n")], [write("a.txt", "2\n")]]), json!([only(1), only(1)])), |_| {}).await;
    assert!(t.done(&id).await.flow.unwrap().held.contains("still there"));
}

#[tokio::test(flavor = "multi_thread")]
async fn each_round_may_be_reminded_of_the_check() {
    let Some(t) = setup("flow-nudge") else { return };
    t.checks_with("cat a.js").await;
    // Tota runs nothing itself in a task that goes by others' words.
    let work = json!([[plan(), write("a.js", "1\n")], [bash("cat a.js")], [write("a.js", "2\n")], [bash("cat a.js")]]);
    let id = t.flows(&flow("nudge", work, json!([wrong("Bad", false), fine()])), |r| (r.untrusted, r.no_ask) = (true, false)).await;
    for _ in 0..2 {
        t.gate(&id, "command", json!({ "approved": true })).await;
    }
    let r = t.done(&id).await;
    assert!(!r.flow.as_ref().unwrap().passed.is_empty() && reviews("nudge") == 2, "{r:#?}");
}

/// A workflow of the user's own: other reviewers, in their order, with their own instructions, and one round.
#[tokio::test(flavor = "multi_thread")]
async fn a_workflow_can_be_made_ones_own() {
    let Some(t) = setup("flow-own") else { return };
    t.checks_with("exit 1").await;
    let look = |id: &str, name: &str, notes: &str| Review { id: id.into(), name: name.into(), notes: notes.into(), ..Default::default() };
    let mine = Workflow {
        id: "careful".into(), name: "Careful".into(), notes: "Say hello in every file.".into(), test: false, rounds: 1,
        reviews: vec![look("security", "Security", "Look for leaks."), look("review", "Review", "")], ..Default::default()
    };
    let mut c = t.engine.config();
    c.workflows = vec![mine];
    c.workspaces.entry(t.place().await).or_default().workflow = "careful".into();
    t.engine.save_config(c).unwrap();
    let leaves_out = json!([["submit_verdict", { "summary": "Read it.", "points": [], "findings": [] }]]);
    let work = json!([[plan(), write("a.txt", "bad\n")], [write("a.txt", "good\n")]]);
    let id = t.flows(&flow("own", work, json!([wrong("Leaks", false), fine(), leaves_out])), |r| r.flow = "usual".into()).await;
    // It keeps the workflow it began with, whatever happens to that.
    let mut c = t.engine.config();
    c.workflows.clear();
    t.engine.save_config(c).unwrap();
    let r = t.done(&id).await;
    let f = r.flow.as_ref().unwrap();
    assert_eq!(f.steps.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["plan", "code", "security", "review", "fix", "pr"]);
    // The failing check is not part of it, and both saw the files that passed.
    assert!(!f.passed.is_empty() && r.messages.iter().all(|m| m.tool.as_deref() != Some("check")), "{r:#?}");
    assert_eq!((reviews("own"), f.round, state(&r, "security"), state(&r, "review")), (3, 1, State::Done, State::Done));
    let order: Vec<_> = marks(&r).into_iter().filter(|(s, _)| *s != "plan").collect();
    assert_eq!(order, [("security", State::Now), ("security", State::Failed), ("security", State::Now), ("security", State::Done), ("review", State::Now), ("review", State::Done)]);
    // What the first one proved still stands.
    assert!(f.goals.iter().all(|g| g.met == "yes"), "{:?}", f.goals);

    // One round is one round.
    let mut c = t.engine.config();
    c.workflows = vec![Workflow { rounds: 1, test: false, ..Default::default() }];
    t.engine.save_config(c).unwrap();
    let work = json!([[plan(), write("a.txt", "1\n")], [write("a.txt", "2\n")]]);
    let id = t.flows(&flow("once", work, json!([wrong("One", false), wrong("Two", false)])), |_| {}).await;
    let r = t.done(&id).await;
    assert!(r.flow.as_ref().unwrap().held.contains("went back once"), "{:?}", r.flow);
}

/// Both workflows with the real pi and the model it is set up with, which costs money. Run it alone:
/// `cargo test --test e2e -- --ignored --exact flow::live_workflows --nocapture`
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn live_workflows() {
    let dir = tota_lib::util::real_path(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap().join("target/e2e").join(format!("live-{}", std::process::id()));
    let repo = dir.join("shop");
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::write(repo.join("package.json"), r#"{ "name": "shop", "type": "module", "scripts": { "test": "node --test" } }"#).unwrap();
    std::fs::write(repo.join("cart.js"), "/** What a cart costs, in cents. */\nexport function total(items) {\n  let sum = 0;\n  for (const item of items) sum += item.price * item.qty * (1 - (item.discount ?? 0));\n  return Math.floor(sum);\n}\n").unwrap();
    std::fs::write(repo.join("cart.test.js"), "import test from 'node:test';\nimport assert from 'node:assert';\nimport { total } from './cart.js';\n\ntest('adds up', () => assert.equal(total([{ price: 500, qty: 2 }]), 1000));\n").unwrap();
    sh(&repo, "git init -q -b main && git config user.email t@t && git config user.name t && git add -A && git commit -qm init");
    let engine = Engine::new(dir.join("home"), Arc::new(|_, _| {}));
    let mut c = engine.config();
    // For both together.
    (c.daily_cap_usd, c.max_concurrent) = (3.0, 2);
    engine.save_config(c).unwrap();
    let t = T { engine, repo };
    t.checks_with("npm test").await;
    let start = async |flow: &str, prompt: &str| t.start_with(prompt, "code", |r| (r.flow, r.no_ask) = (flow.into(), true)).await;
    let ids = [
        start("feature", "Add a function `split(items, people)` to cart.js that splits the total of a cart between people, in whole cents. It gives a list with what each person pays.").await,
        start("bug", "A line of 1 item at 999 cents with a 10% discount is charged 899 cents. It should be rounded to the nearest cent per line.").await,
    ];
    let end = std::time::Instant::now() + Duration::from_secs(900);
    while ids.iter().any(|id| t.engine.held(id)) && std::time::Instant::now() < end {
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    for id in &ids {
        let r = t.engine.get_run(id).unwrap();
        let f = r.flow.as_ref().unwrap();
        println!("== {:?} {} ${:.2} held={:?} round={} {}", r.status, r.title, r.cost_usd, f.held, f.round, dir.display());
        assert!(!f.passed.is_empty() && f.goals.iter().all(|g| !g.met.is_empty()), "{r:#?}");
    }
    t.engine.kill_all();
}
