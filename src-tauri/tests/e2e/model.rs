//! Every order in which things can happen to a few tasks, looked at one by one: starting, queueing, pausing, stopping,
//! failing, and closing the app. What decides is the real code of `line`. `the_engine_does_what_the_model_says` keeps
//! the rest of this model true: it lets the real engine go through the same steps.

use super::*;
use stateright::{Checker, Model, Property};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use tota_lib::line;
use tota_lib::store::PartOf;

/// A task, as far as this goes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Task {
    /// None: it is not there yet.
    status: Option<Status>,
    line: Option<u64>,
    /// When its turn in the queue came, counted from the first.
    went: Option<u64>,
    seen: bool,
    /// Someone was told that it may start, and has not done it yet.
    checked: bool,
    worker: bool,
    /// It was told to stop, and has not heard it yet.
    stop: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct State {
    tasks: Vec<Task>,
    paused: bool,
    /// Whom the pause has yet to reach.
    telling: Vec<usize>,
    /// What went wrong at the last start.
    wrong: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Act {
    /// Starting a task, or going on with one, asks first whether it can run and then does it.
    Check(usize),
    Start(usize),
    Queue(usize),
    /// A worker looks whether it is its turn.
    Claim(usize),
    Finish(usize, Status),
    Ask(usize),
    Answer(usize),
    Stop(usize),
    HearStop(usize),
    Pause,
    TellNext,
    Resume,
    StartNow(usize),
    /// Puts this one first.
    First(usize),
    Look(usize),
    /// The app closes and opens.
    Restart,
}

struct Tota {
    /// The project of each task.
    projects: Vec<u8>,
    max: usize,
    /// The second of the two is a part that needs the first. See `research`.
    needs: Option<(usize, usize)>,
}

static BLANK: LazyLock<Run> = LazyLock::new(|| {
    serde_json::from_value(serde_json::json!({ "id": "", "title": "", "mode": "ask", "workspace": "", "status": "queued", "createdAt": 0, "updatedAt": 0 })).expect("a run")
});

fn name(i: usize) -> String {
    format!("t{i}")
}

impl Tota {
    fn part(&self, i: usize) -> PartOf {
        PartOf { id: name(i), needs: self.needs.iter().filter(|(_, needy)| *needy == i).map(|(first, _)| name(*first)).collect() }
    }

    /// It is in the queue, and what it needs did not end well, or not yet.
    fn held(&self, s: &State, i: usize) -> bool {
        self.needs.is_some_and(|(first, needy)| needy == i && s.tasks[first].status != Some(Status::Done))
    }

    /// The same tasks as the engine has them.
    fn runs(&self, s: &State) -> HashMap<String, Run> {
        let all = s.tasks.iter().enumerate();
        all.filter_map(|(i, t)| {
            let run = Run { id: name(i), workspace: self.projects[i].to_string(), status: t.status?, line: t.line, line_at: t.went, seen: t.seen, part: Some(self.part(i)), ..BLANK.clone() };
            Some((name(i), run))
        })
        .collect()
    }

    fn after(&self, last: &State, act: Act) -> Option<State> {
        let mut s = last.clone();
        s.wrong = None;
        let is = |i: usize, status: Status| last.tasks[i].status == Some(status);
        let active = |t: &Task| matches!(t.status, Some(Status::Queued | Status::Running | Status::Waiting));
        let lined = |t: &Task| t.line.is_some() && t.status == Some(Status::Queued);
        match act {
            Act::Check(i) => {
                let t = &mut s.tasks[i];
                if s.paused || t.checked || active(t) || t.worker {
                    return None;
                }
                t.checked = true;
            }
            Act::Start(i) => {
                let t = &mut s.tasks[i];
                if !t.checked {
                    return None;
                }
                (t.checked, t.worker, t.status, t.seen) = (false, true, Some(Status::Queued), false);
            }
            Act::Queue(i) => {
                if last.tasks[i].status.is_some() || last.tasks[i].checked {
                    return None;
                }
                let place = line::last(&self.runs(last));
                let t = &mut s.tasks[i];
                (t.worker, t.status, t.line) = (true, Some(Status::Queued), Some(place));
            }
            Act::Claim(i) => {
                if !last.tasks[i].worker || !is(i, Status::Queued) {
                    return None;
                }
                let mut runs = self.runs(last);
                let now = last.tasks.iter().filter_map(|t| t.went).max().map_or(0, |n| n + 1);
                if !line::claim(&mut runs, &name(i), last.paused, self.max, now) {
                    return None;
                }
                let r = &runs[&name(i)];
                (s.tasks[i].status, s.tasks[i].line, s.tasks[i].went) = (Some(r.status), r.line, r.line_at);
                // What the user counts on, said without the code that decides.
                if lined(&last.tasks[i]) {
                    let others = || last.tasks.iter().enumerate().filter(|(j, _)| *j != i && self.projects[*j] == self.projects[i]);
                    if self.held(last, i) {
                        s.wrong = Some("a part started before what it needs was done");
                    }
                    if others().any(|(_, t)| t.status == Some(Status::Running) || (t.status == Some(Status::Queued) && t.line.is_none())) {
                        s.wrong = Some("a queued task started next to another one");
                    }
                    if others().any(|(j, t)| lined(t) && t.line < last.tasks[i].line && !self.held(last, j)) {
                        s.wrong = Some("a queued task started before its turn");
                    }
                }
            }
            Act::Finish(i, how) => {
                if !is(i, Status::Running) {
                    return None;
                }
                (s.tasks[i].status, s.tasks[i].worker, s.tasks[i].stop) = (Some(how), false, false);
            }
            Act::Ask(i) => {
                if !is(i, Status::Running) {
                    return None;
                }
                s.tasks[i].status = Some(Status::Waiting);
            }
            Act::Answer(i) => {
                if !is(i, Status::Waiting) {
                    return None;
                }
                s.tasks[i].status = Some(Status::Queued);
            }
            Act::Stop(i) => {
                if !last.tasks[i].worker || last.tasks[i].stop {
                    return None;
                }
                s.tasks[i].stop = true;
            }
            Act::HearStop(i) => {
                let t = &mut s.tasks[i];
                if !t.stop {
                    return None;
                }
                (t.stop, t.worker, t.status, t.line) = (false, false, Some(Status::Stopped), None);
            }
            Act::Pause => {
                if s.paused {
                    return None;
                }
                s.paused = true;
                s.telling = (0..s.tasks.len()).collect();
            }
            Act::TellNext => {
                let i = s.telling.pop()?;
                let t = &mut s.tasks[i];
                t.stop |= t.worker && !lined(t);
            }
            Act::Resume => {
                if !s.paused || !s.telling.is_empty() {
                    return None;
                }
                s.paused = false;
            }
            Act::StartNow(i) => {
                if s.paused || !lined(&last.tasks[i]) {
                    return None;
                }
                s.tasks[i].line = None;
            }
            Act::First(i) => {
                if !lined(&last.tasks[i]) {
                    return None;
                }
                for (id, to) in line::places(&self.runs(last), &self.projects[i].to_string(), &[name(i)]) {
                    let j = (0..s.tasks.len()).find(|j| name(*j) == id)?;
                    s.tasks[j].line = Some(to);
                }
            }
            Act::Look(i) => {
                if !is(i, Status::Error) || last.tasks[i].seen {
                    return None;
                }
                s.tasks[i].seen = true;
            }
            Act::Restart => {
                for t in &mut s.tasks {
                    if active(t) && !lined(t) {
                        t.status = Some(Status::Stopped);
                    }
                    (t.checked, t.stop, t.worker) = (false, false, lined(t));
                }
                (s.paused, s.telling) = (false, vec![]);
            }
        }
        // Counted anew, or there would be no end to it. Only the order counts.
        let mut at: Vec<u64> = s.tasks.iter().filter_map(|t| t.went).collect();
        at.sort_unstable();
        s.tasks.iter_mut().for_each(|t| t.went = t.went.map(|w| at.iter().position(|a| *a == w).unwrap_or(0) as u64));
        (s != *last).then_some(s)
    }

    fn acts(&self) -> Vec<Act> {
        let each = (0..self.projects.len()).flat_map(|i| {
            [
                Act::Check(i), Act::Start(i), Act::Queue(i), Act::Claim(i), Act::Finish(i, Status::Done), Act::Finish(i, Status::Error), Act::Ask(i), Act::Answer(i),
                Act::Stop(i), Act::HearStop(i), Act::StartNow(i), Act::First(i), Act::Look(i),
            ]
        });
        each.chain([Act::Pause, Act::TellNext, Act::Resume, Act::Restart]).collect()
    }

    fn empty(&self) -> State {
        let none = Task { status: None, line: None, went: None, seen: false, checked: false, worker: false, stop: false };
        State { tasks: vec![none; self.projects.len()], paused: false, telling: vec![], wrong: None }
    }

    /// Whether every queue goes on by itself, or has a reason not to.
    fn goes_on(&self, s: &State) -> bool {
        let runs = self.runs(s);
        let of = |p: u8| s.tasks.iter().zip(&self.projects).filter(move |(_, q)| **q == p).map(|(t, _)| t);
        s.paused || s.tasks.iter().filter(|t| t.status == Some(Status::Running)).count() >= self.max || self.projects.iter().all(|p| {
            let busy = of(*p).any(|t| t.status == Some(Status::Running) || (t.status == Some(Status::Queued) && t.line.is_none()));
            let mut went: Vec<&Task> = of(*p).filter(|t| t.went.is_some() && !(t.status == Some(Status::Queued) && t.line.is_some())).collect();
            went.sort_by_key(|t| std::cmp::Reverse(t.went));
            let failing = went.len() > 1 && went[..2].iter().all(|t| t.status == Some(Status::Error) && !t.seen);
            let mut queue = runs.values().filter(|r| r.lined() && r.workspace == p.to_string() && !(0..s.tasks.len()).any(|i| r.id == name(i) && self.held(s, i))).peekable();
            busy || failing || queue.peek().is_none() || queue.any(|r| line::claim(&mut runs.clone(), &r.id, false, self.max, 9))
        })
    }
}

impl Model for Tota {
    type State = State;
    type Action = Act;

    fn init_states(&self) -> Vec<State> {
        vec![self.empty()]
    }

    fn actions(&self, _: &State, acts: &mut Vec<Act>) {
        acts.extend(self.acts());
    }

    fn next_state(&self, last: &State, act: Act) -> Option<State> {
        self.after(last, act)
    }

    fn properties(&self) -> Vec<Property<Self>> {
        vec![
            Property::always("no more at once than the user allows", |m: &Tota, s: &State| s.tasks.iter().filter(|t| t.status == Some(Status::Running)).count() <= m.max),
            Property::always("the queue keeps its order, one at a time", |_, s: &State| s.wrong.is_none()),
            Property::always("while paused, nothing runs that is not about to stop", |_, s: &State| !s.paused || !s.telling.is_empty() || s.tasks.iter().all(|t| t.status != Some(Status::Running) || t.stop)),
            Property::always("what is in the queue has someone who waits for its turn", |_, s: &State| s.tasks.iter().all(|t| t.worker || t.status != Some(Status::Queued))),
            Property::always("a queue never stands still without a reason", |m, s: &State| m.goes_on(s)),
            // The model gets to where these matter.
            Property::sometimes("a queue goes on after two failures", |_, s: &State| s.tasks.iter().filter(|t| t.status == Some(Status::Error)).count() == 2 && s.tasks.iter().any(|t| t.status == Some(Status::Running) && t.went.is_some())),
            Property::sometimes("a queue outlives a pause", |_, s: &State| s.paused && s.tasks.iter().any(|t| t.line.is_some() && t.worker)),
        ]
    }
}

fn check(projects: &[u8], max: usize, needs: Option<(usize, usize)>) {
    let done = Tota { projects: projects.to_vec(), max, needs }.checker().threads(4).spawn_bfs().join();
    println!("{projects:?}, {max} at once: {} states", done.unique_state_count());
    done.assert_properties();
}

#[test]
fn one_project_in_every_order() {
    check(&[0, 0, 0], 2, None);
}

#[test]
fn a_part_that_needs_another_in_every_order() {
    check(&[0, 0, 0], 2, Some((0, 1)));
}

#[test]
fn two_projects_that_share_a_slot_in_every_order() {
    check(&[0, 0, 1], 1, None);
}

// ---- the real engine ---------------------------------------------------------

/// What a task that starts with HELD does next. Until this says so, it does nothing.
static NEXT: Mutex<Vec<(String, Value)>> = Mutex::new(vec![]);

/// The name of a held task, if this is a request of one.
pub fn held(body: &Value) -> Option<String> {
    let said = body["messages"].as_array()?.iter().rfind(|m| m["role"] == "user")?["content"].clone();
    let said = said.as_str().map(str::to_string).or_else(|| Some(said.as_array()?.iter().filter_map(|c| c["text"].as_str()).collect()))?;
    name_in(&said).map(str::to_string)
}

/// What was not heard before a restart comes along with the next message.
fn name_in(said: &str) -> Option<&str> {
    said.lines().last()?.strip_prefix("HELD ")
}

/// Waits until it may go on. False when nobody waits for the reply anymore.
pub async fn released(name: &str, s: &mut tokio::net::TcpStream) -> bool {
    let mut end = [0; 1];
    loop {
        tokio::select! {
            n = s.read(&mut end) => if n.unwrap_or(0) == 0 { return false },
            _ = tokio::time::sleep(Duration::from_millis(10)) => if NEXT.lock().unwrap().iter().any(|(n, _)| n == name) { return true },
        }
    }
}

pub fn order(said: &str) -> Option<Value> {
    let name = name_in(said)?;
    let mut all = NEXT.lock().unwrap();
    let i = all.iter().position(|(n, _)| n == name)?;
    Some(all.remove(i).1)
}

type Seen = Vec<Option<(Status, bool, bool)>>;

/// What the user sees of it: how each task is, whether it is in the queue, and whether they looked at a failure.
fn seen(s: &State) -> Seen {
    s.tasks.iter().map(|t| t.status.map(|now| (now, t.line.is_some() && now == Status::Queued, t.seen && now == Status::Error))).collect()
}

impl Tota {
    /// Every way in which it can go on by itself, up to where nothing more happens.
    fn settled(&self, from: impl IntoIterator<Item = State>) -> Vec<State> {
        let (mut open, mut known, mut ends) = (from.into_iter().collect::<Vec<_>>(), HashSet::new(), vec![]);
        while let Some(s) = open.pop() {
            if !known.insert(s.clone()) {
                continue;
            }
            let itself = (0..s.tasks.len()).flat_map(|i| [Act::Claim(i), Act::HearStop(i)]).chain([Act::TellNext]);
            let next: Vec<State> = itself.filter_map(|a| self.after(&s, a)).collect();
            if next.is_empty() { ends.push(s) } else { open.extend(next) }
        }
        ends
    }

    /// What the user does, from start to end.
    fn does(&self, s: &State, act: Act) -> Option<State> {
        match act {
            Act::Check(_) | Act::Claim(_) | Act::HearStop(_) | Act::TellNext => None,
            Act::Start(i) => self.after(&self.after(s, Act::Check(i))?, act),
            _ => self.after(s, act),
        }
    }
}

/// Goes through steps that a user could take, in the model and in the engine, and compares the two after each.
async fn replay(seed: u64, projects: &[u8], max: usize, needs: Option<(usize, usize)>, steps: usize) {
    let Some(mut t) = setup(&format!("model-{seed}-0")) else { return };
    let m = Tota { projects: projects.to_vec(), max, needs };
    let mut cfg = t.engine.config();
    cfg.max_concurrent = max;
    t.engine.save_config(cfg).unwrap();
    let elsewhere = t.repo.with_file_name("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let (mut ids, mut could_be) = (vec![None::<String>; projects.len()], vec![m.empty()]);
    let (mut random, mut used, mut story) = (seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1, HashMap::new(), vec![]);
    for step in 0..steps {
        // Of what can be done in every state it could be in, one of what was done least.
        let can: Vec<Act> = m.acts().into_iter().filter(|a| could_be.iter().all(|s| m.does(s, *a).is_some())).collect();
        let kind = |a: &Act| match a {
            Act::Finish(_, how) => format!("{how:?}"),
            a => format!("{a:?}").split('(').next().unwrap_or("").to_string(),
        };
        // It begins with a queue. What needs one goes first later on, as it is not often possible.
        let new = |what: &str| can.iter().copied().filter(|a| kind(a) == what && !used.contains_key(what)).collect::<Vec<Act>>();
        let rare = [new("First"), new("StartNow")].into_iter().find(|a| !a.is_empty()).unwrap_or_default();
        let can = match step {
            0 => vec![Act::Start(0)],
            1..=3 => vec![Act::Queue(step)],
            _ if !rare.is_empty() => rare,
            _ => can,
        };
        let least = can.iter().map(|a| used.get(&kind(a)).copied().unwrap_or(0)).min().unwrap();
        let few: Vec<Act> = can.into_iter().filter(|a| used.get(&kind(a)).copied().unwrap_or(0) == least).collect();
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        let act = few[(random % few.len() as u64) as usize];
        *used.entry(kind(&act)).or_insert(0) += 1;
        story.push(act);

        let name = |i: usize| format!("{seed}-{i}");
        let id = |i: usize| ids[i].clone().unwrap();
        let next = |i: usize, what: Value| NEXT.lock().unwrap().push((name(i), what));
        let e = t.engine.clone();
        match act {
            Act::Start(i) if ids[i].is_some() => e.send(&id(i), &format!("HELD {}", name(i))).unwrap(),
            Act::Start(i) | Act::Queue(i) => {
                let there = if projects[i] == 0 { &t.repo } else { &elsewhere }.display().to_string();
                ids[i] = Some(t.start_with(&format!("HELD {}", name(i)), "ask", |r| (r.queue, r.workspace, r.part) = (matches!(act, Act::Queue(_)), there, Some(m.part(i)))).await);
            }
            Act::Finish(i, Status::Error) => next(i, json!({ "error": "bad key" })),
            Act::Finish(i, _) => next(i, say("Done.")),
            Act::Ask(i) => next(i, call("ask_user", json!({ "question": "Tabs?" }))),
            Act::Answer(i) => {
                let gate = e.get_run(&id(i)).unwrap().gates[0].id.clone();
                e.answer(&id(i), &gate, json!({ "answer": "Yes" })).unwrap();
            }
            Act::Stop(i) => e.stop(&id(i)),
            Act::Pause => e.set_paused(true),
            Act::Resume => e.set_paused(false),
            Act::StartNow(i) => line::start_now(&e, &id(i)).unwrap(),
            Act::First(i) => line::order(&e, &[id(i)]).unwrap(),
            Act::Look(i) => e.mark_seen(&[id(i)]),
            Act::Restart => {
                // The files as they are now, for another Tota. The old one ends with what it still does.
                let home = e.paths.home.clone();
                // A change is there for a moment before it is on the disk.
                let written = |id: &String| {
                    let file = std::fs::read_to_string(e.paths.run(id)).unwrap_or_default();
                    serde_json::from_str::<Value>(&file).ok() == serde_json::to_value(e.get_run(id).unwrap()).ok()
                };
                let until = std::time::Instant::now() + Duration::from_secs(30);
                while !ids.iter().flatten().all(written) {
                    assert!(std::time::Instant::now() < until, "not written down after {story:?}");
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                let new = t.repo.with_file_name(format!("home-{step}"));
                copy(&home, &new);
                for id in ids.iter().flatten() {
                    e.stop(id);
                }
                t.engine = Engine::new(new, Arc::new(|_, _| {}));
                line::resume(&t.engine);
            }
            _ => unreachable!("{act:?}"),
        }

        let ends = m.settled(could_be.iter().filter_map(|s| m.does(s, act)));
        let real = || -> Seen {
            ids.iter().map(|id| id.as_ref().map(|id| t.engine.get_run(id).unwrap()).map(|r| (r.status, r.lined(), r.seen))).collect()
        };
        let until = std::time::Instant::now() + Duration::from_secs(60);
        // A stand-in that asks or ends has let go of the task before the next step.
        let free = || ids.iter().flatten().all(|id| t.engine.get_run(id).unwrap().active() || !t.engine.held(id));
        while !ends.iter().any(|s| seen(s) == real()) || !free() {
            assert!(std::time::Instant::now() < until, "after {story:?} the engine has {:?}, and the model {:?}", real(), ends.iter().map(seen).collect::<Vec<_>>());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let now = real();
        could_be = ends.into_iter().filter(|s| seen(s) == now).collect();
        // Nothing else happens by itself.
        if matches!(act, Act::Pause | Act::Stop(_) | Act::Finish(_, Status::Error)) {
            tokio::time::sleep(Duration::from_millis(700)).await;
            assert_eq!(real(), now, "a moment after {story:?}");
        }
    }
    println!("{seed}: {story:?}");
    assert!(used.contains_key("First") && used.contains_key("StartNow"), "{story:?}");
    for id in ids.iter().flatten() {
        t.engine.stop(id);
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for f in std::fs::read_dir(from).unwrap().flatten() {
        // One that is being written has another name for a moment.
        if f.path().is_dir() { copy(&f.path(), &to.join(f.file_name())) } else { _ = std::fs::copy(f.path(), to.join(f.file_name())) }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_engine_does_what_the_model_says() {
    // Other steps with other numbers: `TOTA_SEED=40 cargo test --test e2e the_engine_does`.
    let n = std::env::var("TOTA_SEED").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
    tokio::join!(replay(n, &[0; 5], 2, Some((1, 2)), 20), replay(n + 1, &[0, 0, 1, 0, 1], 1, None, 20), replay(n + 2, &[0, 1, 0, 0, 1], 2, None, 20));
}
