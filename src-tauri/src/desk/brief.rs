//! The morning brief: what happened since the last day the user worked, and what an agent kept of it.
//! Decisions stay for later plans, follow-ups until the user ticks them off.

use super::{Plan, PlanStep, Saved, announce, change, cut, one_line, saved};
use crate::day;
use crate::engine::{Engine, untrusted_block};
use crate::git::base_name;
use crate::plan::only_plans;
use crate::store::{AuditEntry, Message, Run, Source, Status, read_audit_between};
use crate::threads;
use crate::util::{is_today, now_ms};
use chrono::{Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

/// More than this at once is a transcript, not what matters.
const AT_ONCE: usize = 10;
const OPEN: usize = 50;
const TEXT: usize = 200;
const DAY_MS: u64 = 86_400_000;
/// How long a decision is told to later plans.
const RECENT_MS: u64 = 14 * DAY_MS;
/// What is dealt with is remembered for longer, so that it isn't saved again.
const REMEMBER_MS: u64 = 90 * DAY_MS;
const TASKS: usize = 30;
const EVENTS: usize = 40;

/// Where something came from, as Tota knows it. It may be gone by the time the user goes there.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Origin {
    /// A task's id, a desk item's key, or the address of a pull request.
    pub key: String,
    /// Like a desk item's, or `task`.
    pub kind: String,
    pub title: String,
    pub url: String,
    pub workspace: String,
    pub source: Option<Source>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Note {
    pub id: String,
    /// decision | follow_up
    pub kind: String,
    pub text: String,
    /// Follow-ups: who the user has to get back to, if it is a person.
    pub who: String,
    pub from: Origin,
    /// The local date it is from.
    pub day: String,
    pub at: u64,
    /// Follow-ups: when the user ticked it off.
    pub done_at: Option<u64>,
    /// The user took it away. Kept, so that the next plan doesn't bring it back.
    pub gone: bool,
    /// When that was. Unset in older files.
    pub gone_at: Option<u64>,
    /// It is gone because a newer one took its place, not because the user took it away.
    pub replaced: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Recap {
    day: String,
    text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Kept {
    notes: Vec<Note>,
    recap: Recap,
}

/// What happened on one day, in numbers.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Facts {
    pub finished: usize,
    pub failed: usize,
    pub opened: usize,
    pub merged: usize,
    /// Replies, comments and reviews.
    pub sent: usize,
}

/// The card above the plan.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Brief {
    /// The last day the user worked, `2026-12-27`. Empty if Tota knows of none.
    pub day: String,
    pub recap: String,
    pub facts: Facts,
    pub decisions: Vec<Note>,
    /// Open ones, and those ticked off today, which can still be undone.
    pub follow_ups: Vec<Note>,
}

/// What a task was shown of the day. It can only refer to that.
#[derive(Default)]
pub(crate) struct Told {
    day: String,
    /// Each with the date it was last worked on, if that is known.
    origins: HashMap<String, (Origin, String)>,
}

impl Told {
    pub fn add(&mut self, from: Origin) {
        self.origins.entry(from.key.clone()).or_insert((from, String::new()));
    }
}

fn local(at: u64, how: &str) -> String {
    Local.timestamp_millis_opt(at as i64).single().map_or(String::new(), |t| t.format(how).to_string())
}

fn date_of(at: u64) -> String {
    local(at, "%Y-%m-%d")
}

fn short(text: &str, most: usize) -> String {
    cut(&one_line(text), most)
}

// ---- what happened -----------------------------------------------------------

/// One task, with what was said in it since then.
struct Worked {
    origin: Origin,
    status: Status,
    line: String,
    /// When something was done in it.
    at: Vec<u64>,
    said: Vec<(u64, String)>,
    /// What it asked the user.
    asked: Vec<(u64, String)>,
    merged: Option<(u64, String)>,
    /// It only put the user's day in order.
    planning: bool,
}

struct Past {
    /// Newest task first.
    runs: Vec<Worked>,
    log: Vec<AuditEntry>,
}

/// The first message of a task that something else started is Tota's, and may quote others.
fn said_by_user(r: &Run) -> impl Iterator<Item = &Message> {
    let made_by_tota = r.source.is_some() || r.desk_key.is_some() || r.routine_id.is_some() || r.parent.is_some() || r.sets_up || only_plans(r);
    r.messages.iter().filter(|m| m.role == "user").skip(usize::from(made_by_tota)).filter(|m| m.from.is_none())
}

/// What the user has of it, in a sentence or two.
fn came_of(r: &Run) -> String {
    let last = |role: &str| r.messages.iter().rev().find(|m| m.role == role && !m.reviewer).map(|m| short(&m.text, 300)).unwrap_or_default();
    let summary = r.evidence.as_ref().and_then(|e| e["summary"].as_str()).unwrap_or("");
    let mut all = vec![match (&r.report, r.status) {
        (_, Status::Error) => last("error"),
        (Some(p), _) => format!("Verdict: {}. {}", p.verdict, short(&p.summary, 300)),
        _ if !summary.is_empty() => short(summary, 300),
        _ if r.active() => String::new(),
        _ => last("assistant"),
    }];
    match &r.pr {
        Some(p) => all.push(format!("Pull request {} is {}.", p.url, p.state.to_lowercase())),
        None if r.outcome.as_deref() == Some("applied") => all.push("The user applied the changes.".into()),
        None if r.outcome.as_deref() == Some("discarded") => all.push("The user discarded the changes.".into()),
        None => {}
    }
    all.retain(|t| !t.is_empty());
    all.join(" ")
}

/// A task, with what it is about: that is where a link leads once the task is deleted.
pub(crate) fn of_task(r: &Run) -> Origin {
    let source = r.source.clone();
    let url = r.pr.as_ref().map(|p| p.url.clone()).filter(|u| !u.is_empty()).or(source.as_ref().map(|s| s.url.clone())).unwrap_or_default();
    Origin { key: r.id.clone(), kind: "task".into(), title: short(&r.title, TEXT), url, workspace: r.workspace.clone(), source }
}

fn worked(r: &Run) -> Worked {
    let mut line = format!("- [{}] {} ({}, {})", r.id, short(&r.title, TEXT), threads::state(r), base_name(Path::new(&r.workspace)));
    let result = came_of(r);
    if !result.is_empty() {
        line += &format!("\n  {result}");
    }
    Worked {
        origin: of_task(r),
        status: r.status,
        line,
        at: std::iter::once(r.created_at).chain(r.messages.iter().map(|m| m.at)).collect(),
        said: said_by_user(r).map(|m| (m.at, short(&m.text, 300))).collect(),
        asked: r.messages.iter().filter(|m| m.tool.as_deref() == Some("ask_user")).map(|m| (m.at, short(&m.text, TEXT))).collect(),
        merged: r.pr.as_ref().filter(|p| p.merged_at > 0).map(|p| (p.merged_at, p.url.clone())),
        planning: only_plans(r),
    }
}

fn past(e: &Engine, me: &str, from: u64, to: u64) -> Past {
    let within = |at: u64| (from..to).contains(&at);
    let log = read_audit_between(&e.paths, from, to);
    let logged: HashSet<&str> = log.iter().filter_map(|a| a.run_id.as_deref()).collect();
    let runs = e.pick_runs(|r| {
        let touched = within(r.created_at) || r.messages.iter().any(|m| within(m.at)) || r.pr.as_ref().is_some_and(|p| within(p.merged_at)) || logged.contains(r.id.as_str());
        (r.id != me && touched).then(|| (r.created_at, worked(r)))
    });
    let mut runs: Vec<(u64, Worked)> = runs;
    runs.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    Past { runs: runs.into_iter().map(|(_, w)| w).collect(), log }
}

/// What was sent or settled, in words.
fn deed(action: &str) -> Option<&'static str> {
    Some(match action {
        "open_pr" => "Opened pull request",
        "update_pr" => "Updated pull request",
        "merge" => "Merged pull request",
        "slack_reply" => "Sent a Slack reply:",
        "post_review" => "Posted a review:",
        "answer_comments" => "Answered the reviewers of",
        "report_back" => "Posted the pull request's link to",
        "linear_comment" | "jira_comment" | "sentry_comment" | "github_comment" => "Commented on",
        "linear_issue" | "jira_issue" | "github_issue" | "gitlab_issue" => "Created an issue in",
        "apply" => "The user applied",
        "discard" => "The user discarded the changes of",
        "autopilot_stopped" => "Stopped and left it to the user:",
        _ => return None,
    })
}

const SENT: [&str; 7] = ["github_comment", "slack_reply", "post_review", "answer_comments", "linear_comment", "jira_comment", "sentry_comment"];

/// An answer of the user, as someone else would tell it. Allowing a command says nothing about the work, unless they added a word.
fn decided(a: &AuditEntry, runs: &[Worked]) -> Option<String> {
    let added = short(&a.feedback, 200);
    let by_user = matches!(a.action.as_str(), "plan" | "question" | "prompt" | "step_limit" | "integration" | "sensitive_path" | "thread" | "setting") || (a.action == "command" && !added.is_empty());
    if !by_user || a.detail.contains(" without asking: ") {
        return None;
    }
    // Their own words count most, so a long command must not push them out.
    let said = if added.is_empty() { short(&a.detail, 300) } else { short(a.detail.strip_suffix(&a.feedback).unwrap_or(&a.detail), 160).trim_end_matches('.').to_string() };
    let said = match said.strip_prefix("You ") {
        Some(rest) => format!("The user {rest}"),
        None if said.starts_with("Approved") || said.starts_with("Declined") => format!("The user {}{}", said[..1].to_lowercase(), &said[1..]),
        // Noted by Tota itself, such as a thread that was started.
        None => return None,
    };
    let question = (a.action == "question").then(|| runs.iter().find(|w| Some(&w.origin.key) == a.run_id.as_ref())?.asked.iter().rev().find(|(at, _)| *at <= a.at)).flatten();
    let said = question.map_or(said.clone(), |(_, q)| format!("{said} (to the question \"{q}\")"));
    Some(if added.is_empty() { said } else { format!("{said}, and said: \"{added}\"") })
}

fn pull_origin(url: &str) -> Option<Origin> {
    let (_, n) = url.split_once("/pull/").or(url.split_once("/merge_requests/")).filter(|_| url.starts_with("https://"))?;
    let source = Source::pull(url.into(), n.split(['/', '?', '#']).next()?.parse().ok()?);
    Some(Origin { key: url.into(), kind: "pr".into(), title: source.label.clone(), url: url.into(), source: Some(source), ..Default::default() })
}

/// The newest ones, and how many there are besides.
fn newest(mut all: Vec<(u64, String)>, how: &str, most: usize) -> Vec<String> {
    all.sort_by_key(|(at, _)| *at);
    let more = all.len().saturating_sub(most);
    let mut out: Vec<String> = all.split_off(more).into_iter().map(|(at, text)| format!("- {} {text}", local(at, how))).collect();
    if more > 0 {
        out.insert(0, format!("({more} earlier ones are left out.)"));
    }
    out
}

impl Past {
    /// What happened from `from` up to `to`. Tasks that `shown` has already are not listed again.
    fn tell(&self, from: u64, to: u64, how: &str, shown: &mut HashSet<String>, told: &mut Told) -> String {
        let within = |at: u64| (from..to).contains(&at);
        let mut out = vec![];
        let there = |w: &&Worked| !w.planning && !shown.contains(&w.origin.key) && (w.at.iter().any(|at| within(*at)) || self.log.iter().any(|a| within(a.at) && a.run_id.as_ref() == Some(&w.origin.key)));
        let tasks: Vec<&Worked> = self.runs.iter().filter(there).collect();
        if !tasks.is_empty() {
            out.push("Tasks, as they are now:".to_string());
            out.extend(tasks.iter().take(TASKS).map(|w| w.line.clone()));
            if tasks.len() > TASKS {
                out.push(format!("({} more are left out.)", tasks.len() - TASKS));
            }
        }
        let mut known: Vec<&Worked> = tasks.iter().take(TASKS).copied().collect();

        let run = |id: &str| self.runs.iter().find(|w| w.origin.key == id);
        let mut events: Vec<(u64, String)> = vec![];
        let mut merged: HashSet<&str> = HashSet::new();
        for a in self.log.iter().filter(|a| within(a.at)) {
            let of = a.run_id.as_deref().and_then(run);
            let text = match deed(&a.action) {
                Some(done) => format!("{done} {}", short(&a.detail, 300)),
                None => match decided(a, &self.runs) {
                    Some(text) => text,
                    None => continue,
                },
            };
            if a.action == "merge" {
                merged.insert(&a.detail);
            }
            let place = match of {
                Some(w) => {
                    known.push(w);
                    format!(" [{}] in \"{}\"", w.origin.key, w.origin.title)
                }
                None => pull_origin(&a.detail).map_or(String::new(), |o| {
                    let key = format!(" [{}]", o.key);
                    told.add(o);
                    key
                }),
            };
            events.push((a.at, text + &place));
        }
        for w in &self.runs {
            if let Some((at, url)) = w.merged.as_ref().filter(|(at, url)| within(*at) && !merged.contains(url.as_str())) {
                known.push(w);
                events.push((*at, format!("Merged pull request {url} [{}] in \"{}\"", w.origin.key, w.origin.title)));
            }
        }
        if !events.is_empty() {
            out.push("What was sent, merged and decided:".into());
            out.extend(newest(events, how, EVENTS));
        }

        let mut said: Vec<(u64, String)> = vec![];
        for w in &self.runs {
            for (at, text) in w.said.iter().filter(|(at, _)| within(*at)) {
                known.push(w);
                said.push((*at, format!("in \"{}\" [{}]: {text}", w.origin.title, w.origin.key)));
            }
        }
        if !said.is_empty() {
            out.push("What the user said in their tasks:".into());
            out.extend(newest(said, how, EVENTS));
        }
        // Only what is in the text counts as shown. Of a long list, some was left out.
        let text = out.join("\n");
        for w in known.iter().filter(|w| text.contains(&format!("[{}]", w.origin.key))) {
            shown.insert(w.origin.key.clone());
            let day = w.last_by_user(from, to, &self.log).map(date_of);
            let known = told.origins.entry(w.origin.key.clone()).or_insert_with(|| (w.origin.clone(), String::new()));
            // Otherwise it counts for the last day the user worked.
            known.1 = day.unwrap_or(std::mem::take(&mut known.1));
        }
        text
    }

    fn facts(&self, from: u64, to: u64) -> Facts {
        let within = |at: u64| (from..to).contains(&at);
        let log = || self.log.iter().filter(|a| within(a.at));
        let runs: Vec<&Worked> = self.runs.iter().filter(|w| !w.planning && w.at.iter().any(|at| within(*at))).collect();
        let mut merged: HashSet<&str> = log().filter(|a| a.action == "merge").map(|a| a.detail.as_str()).collect();
        merged.extend(self.runs.iter().filter_map(|w| w.merged.as_ref()).filter(|(at, _)| within(*at)).map(|(_, url)| url.as_str()));
        Facts {
            finished: runs.iter().filter(|w| matches!(w.status, Status::Done | Status::Review)).count(),
            failed: runs.iter().filter(|w| w.status == Status::Error).count(),
            opened: log().filter(|a| a.action == "open_pr").count(),
            merged: merged.len(),
            sent: log().filter(|a| SENT.contains(&a.action.as_str())).count(),
        }
    }
}

impl Worked {
    /// When the user last said or decided something here.
    fn last_by_user(&self, from: u64, to: u64, log: &[AuditEntry]) -> Option<u64> {
        let answers = log.iter().filter(|a| a.run_id.as_ref() == Some(&self.origin.key)).map(|a| a.at);
        self.said.iter().map(|(at, _)| *at).chain(answers).filter(|at| (from..to).contains(at)).max()
    }
}

/// The last plan that is not today's.
fn last_plan(s: &Saved) -> Option<&Plan> {
    s.plan.as_ref().filter(|p| !is_today(p.at)).or(s.before.as_ref())
}

/// Whether a step still waits, the way the plan ticks them off. `needs` says it of a task.
fn is_left(step: &PlanStep, runs: &[Run], items: &[super::DeskItem], needs: impl Fn(&Run) -> bool) -> bool {
    if step.kind == "task" {
        return runs.iter().any(|r| r.id == step.key && !r.archived && (r.active() || r.status == Status::Error || needs(r)));
    }
    items.iter().any(|i| i.key == step.key && !i.dismissed)
}

fn about(n: &Note) -> String {
    let who = if n.who.is_empty() { String::new() } else { format!("with {}, ", n.who) };
    format!("- [{}] {} ({who}from \"{}\", {})", n.id, n.text, n.from.title, local(if n.day.is_empty() { n.at } else { day_start(&n.day).unwrap_or(n.at) }, "%A %-d %B"))
}

fn day_start(date: &str) -> Option<u64> {
    day::span(date.parse().ok()?).map(|(from, _)| from)
}

/// For the agent: what happened since the last day the user worked, and what was kept before.
/// `told` gets everything it can refer to.
pub(crate) fn tell(e: &Engine, me: &str, needs: impl Fn(&Run) -> bool, told: &mut Told) -> String {
    let today = Local::now().date_naive();
    let s = saved(e);
    let mut out = vec![];
    if let Some((date, (from, to))) = day::last_worked(e, today).and_then(|d| Some((d, day::span(d)?))) {
        let now = now_ms() + 1;
        let all = past(e, me, from, now);
        told.day = date.to_string();
        let mut shown = HashSet::new();
        let that_day = all.tell(from, to, "%H:%M", &mut shown, told);
        out.push(format!("{}, the last day the user worked:\n{}", date.format("%A %-d %B"), if that_day.is_empty() { "Nothing of it is left to show." } else { &that_day }));
        let since = all.tell(to, now, "%a %H:%M", &mut shown, told);
        if !since.is_empty() {
            out.push(format!("Since then:\n{since}"));
        }
    }
    if let Some(p) = last_plan(&s) {
        let (runs, items) = (e.list_runs(), super::current(e).items);
        let left: Vec<&PlanStep> = p.steps.iter().filter(|x| is_left(x, &runs, &items, &needs)).collect();
        let list: Vec<String> = left.iter().map(|x| format!("- [{}] {}", x.key, short(&x.title, TEXT))).collect();
        for x in &left {
            // A plan doesn't say what a task is about.
            let task = runs.iter().find(|r| x.kind == "task" && r.id == x.key).map(of_task);
            told.add(task.unwrap_or_else(|| Origin { key: x.key.clone(), kind: x.kind.clone(), title: short(&x.title, TEXT), url: x.url.clone(), workspace: x.workspace.clone(), source: x.source.clone() }));
        }
        let end = if left.is_empty() { ".".into() } else { format!(". Not done yet:\n{}", list.join("\n")) };
        out.push(format!("The last plan, for {}: {} of {} steps done{end}", local(p.at, "%A %-d %B"), p.steps.len() - left.len(), p.steps.len()));
    }
    let mut list = |title: &str, fits: &dyn Fn(&Note) -> bool| {
        let all: Vec<String> = s.brief.notes.iter().rev().filter(|n| fits(n)).take(OPEN).map(about).collect();
        if !all.is_empty() {
            out.push(format!("{title}\n{}", all.join("\n")));
        }
    };
    let recent = |at: u64| now_ms().saturating_sub(at) < RECENT_MS;
    list("Open follow-ups, saved already:", &|n| n.kind == "follow_up" && n.is_live());
    list("Recent decisions, saved already:", &|n| n.kind == "decision" && !n.gone && recent(n.at));
    list("Taken away by the user. Never save these again:", &|n| n.is_unwanted() && recent(n.settled_at()));
    list("Ticked off by the user, or replaced by a newer one. Save one of these again only if it came up again since:", &|n| !n.is_unwanted() && !n.is_live() && recent(n.settled_at()));
    out.join("\n\n")
}

/// Remember what a task was shown, instead of what it was shown before.
pub(crate) fn note_told(e: &Engine, me: &str, told: Told) {
    let mut all = e.desk.told.lock().unwrap();
    all.retain(|id, _| e.get_run(id).is_ok());
    all.insert(me.into(), told);
}

// ---- what is kept --------------------------------------------------------------

/// The words that say what it is about, without their endings and without the names in `who`.
fn words(text: &str) -> BTreeSet<String> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_ascii() || w.len() > 3 || w.chars().any(|c| c.is_ascii_digit())).map(|w| w.to_lowercase().chars().take(5).collect()).collect()
}

fn same_place(a: &Origin, b: &Origin) -> bool {
    let same_source = || match (&a.source, &b.source) {
        (Some(x), Some(y)) => !x.id.is_empty() && x.kind == y.kind && x.id == y.id && x.channel == y.channel && (x.url == y.url || (!x.is_pull() && (x.url.is_empty() || y.url.is_empty()))),
        _ => false,
    };
    a.key == b.key || (!a.url.is_empty() && a.url == b.url) || same_source()
}

fn same_words(a: &Note, b: &Note) -> bool {
    let all = |t: &str| t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect::<Vec<_>>();
    a.kind == b.kind && all(&a.text) == all(&b.text)
}

/// Word for word the same, from the same place. An order or a "not" can turn the meaning around, and two pull requests
/// can wait for the same, so nothing else is surely one.
fn repeats(a: &Note, b: &Note) -> bool {
    alike(a, b) && same_words(a, b)
}

/// It may be the same in other words, as an agent finds new ones each time. It may also be the opposite, so only the agent can tell.
fn alike(a: &Note, b: &Note) -> bool {
    if a.kind != b.kind || !same_place(&a.from, &b.from) {
        return false;
    }
    let named = |n: &Note| -> BTreeSet<String> { n.who.split_whitespace().map(str::to_lowercase).collect() };
    let (x, y) = (named(a), named(b));
    let person = !x.is_empty() && !y.is_empty();
    if person && x.is_disjoint(&y) {
        return false;
    }
    let names = words(&format!("{} {}", a.who, b.who));
    let of = |n: &Note| words(&n.text).difference(&names).cloned().collect::<BTreeSet<_>>();
    let (p, q) = (of(a), of(b));
    let shared = p.intersection(&q).count();
    p == q || p.is_empty() || q.is_empty() || (person && shared > 0) || shared * 2 >= p.len().min(q.len())
}

impl Note {
    fn is_live(&self) -> bool {
        !self.gone && self.done_at.is_none()
    }

    /// Whether its words are taken: it is open, or the user doesn't want it.
    fn counts(&self) -> bool {
        self.is_live() || self.is_unwanted()
    }

    /// When something last happened to it. A follow-up can be open for months before it is ticked off or taken away.
    fn settled_at(&self) -> u64 {
        self.at.max(self.done_at.unwrap_or(0)).max(self.gone_at.unwrap_or(0))
    }

    /// The user took it away themself.
    fn is_unwanted(&self) -> bool {
        self.gone && !self.replaced
    }

    fn how(&self) -> &'static str {
        if self.is_unwanted() { "taken away by the user" } else if self.gone { "replaced by a newer one" } else if self.done_at.is_some() { "ticked off by the user" } else { "saved before" }
    }
}

/// What became of the notes that were given.
#[derive(Default)]
struct Outcome {
    added: usize,
    replaced: usize,
    /// They are there already.
    there: Vec<String>,
    /// They look like one that is there, and wait for the agent to say what they are.
    unsure: Vec<String>,
    full: bool,
}

/// What there is that a note may be: the open one it could replace, and the one with its very words that is dealt with.
/// When it takes the place of `replaced`, only its very words elsewhere are still in question.
fn likeness(old: &[Note], note: &Note, replaced: Option<usize>) -> Option<String> {
    let find = |fits: &dyn Fn(&Note) -> bool| old.iter().enumerate().rev().find(|(i, o)| Some(*i) != replaced && fits(o)).map(|(_, o)| o);
    let mut all: Vec<&Note> = if replaced.is_some() {
        find(&|o| o.counts() && same_words(o, note)).into_iter().collect()
    } else {
        let open = find(&|o| o.is_live() && same_words(o, note)).or_else(|| find(&|o| o.is_live() && alike(o, note)));
        let before = find(&|o| !o.is_live() && same_words(o, note) && (o.is_unwanted() || alike(o, note)));
        open.into_iter().chain(before).collect()
    };
    if all.is_empty() && replaced.is_none() {
        all.extend(find(&|o| alike(o, note)));
    }
    let all: Vec<String> = all.iter().map(|o| format!("[{}] \"{}\" ({}, from \"{}\")", o.id, o.text, o.how(), o.from.title)).collect();
    (!all.is_empty()).then(|| all.join(" and "))
}

impl Kept {
    fn add(&mut self, given: Vec<Given>) -> Outcome {
        let mut out = Outcome::default();
        // Two in one go are meant as two, so each is held against what was there before.
        let before = self.notes.len();
        for Given { note, replaces, new } in given {
            let old = &mut self.notes[..before];
            let replaced = old.iter().position(|o| !replaces.is_empty() && o.id == replaces);
            // The user can take it away or tick it off while the agent is saving, and that stays as they left it.
            if let Some(o) = replaced.map(|i| &old[i]).filter(|o| !o.is_live()) {
                out.unsure.push(format!("- \"{}\" was to replace [{}] \"{}\", which was just {}", note.text, o.id, o.text, o.how()));
                continue;
            }
            // What was ticked off or replaced can come up again.
            let blocks = |o: &Note| o.counts() && repeats(o, &note);
            if let Some((_, o)) = old.iter().enumerate().find(|(i, o)| Some(*i) != replaced && blocks(o)) {
                out.there.push(format!("- \"{}\" ({})", o.text, o.how()));
                continue;
            }
            if let Some(like) = (!new).then(|| likeness(old, &note, replaced)).flatten() {
                out.unsure.push(format!("- \"{}\" looks like {like}", note.text));
                continue;
            }
            if let Some(i) = replaced {
                // Kept, so that the agent is asked before the outdated one comes back.
                (old[i].gone, old[i].gone_at, old[i].replaced) = (true, Some(note.at), true);
                out.replaced += 1;
            } else if note.kind == "follow_up" && self.notes.iter().filter(|o| o.kind == note.kind && o.is_live()).count() >= OPEN {
                out.full = true;
                continue;
            } else {
                out.added += 1;
            }
            self.notes.push(note);
        }
        out
    }

    fn tidy(&mut self) {
        let old = |at: u64| now_ms().saturating_sub(at) > REMEMBER_MS;
        self.notes.retain(|n| if n.kind == "follow_up" && n.is_live() { true } else { !old(n.settled_at()) });
    }
}

/// A note the agent gave, and what it says about those that are there.
#[derive(Debug)]
struct Given {
    note: Note,
    /// The one it takes the place of.
    replaces: String,
    /// It is not one of those there, however much it looks like it.
    new: bool,
}

/// Read what the agent gave, with everything but the words taken from what it was shown.
fn read(args: &Value, told: &Told, kept: &Kept) -> Result<Vec<Given>, String> {
    let now = now_ms();
    let mut all: Vec<Given> = vec![];
    for (list, kind) in [("decisions", "decision"), ("followUps", "follow_up")] {
        let given = args[list].as_array().map(Vec::as_slice).unwrap_or_default();
        if given.len() > AT_ONCE {
            return Err(format!("Keep it to {AT_ONCE} {}, the ones that matter.", if kind == "decision" { "decisions" } else { "follow-ups" }));
        }
        for x in given {
            let key = x["item"].as_str().unwrap_or("").trim().trim_matches(['[', ']']);
            let Some((from, day)) = told.origins.get(key) else {
                return Err(format!("Nothing was saved: \"{}\" is not among what op look showed. Use the ids it gives in brackets, and leave out what has none.", cut(key, 200)));
            };
            let text = one_line(x["text"].as_str().unwrap_or(""));
            if text.is_empty() || text.chars().count() > TEXT {
                return Err(format!("Nothing was saved: say each in one sentence of up to {TEXT} characters."));
            }
            let who = if kind == "follow_up" { short(x["who"].as_str().unwrap_or(""), 60) } else { String::new() };
            let day = [day, &told.day].into_iter().find(|d| !d.is_empty()).cloned().unwrap_or_else(|| date_of(now));
            let note = Note { id: format!("note-{now}-{}", all.len()), kind: kind.into(), text, who, from: from.clone(), day, at: now, ..Default::default() };
            // Two in one go are meant as two, unless they say the same.
            if all.iter().any(|g| repeats(&g.note, &note)) {
                continue;
            }
            let replaces = x["replaces"].as_str().unwrap_or("").trim().trim_matches(['[', ']']).to_string();
            if !replaces.is_empty() && !kept.notes.iter().any(|n| n.id == replaces && n.kind == kind && n.is_live()) {
                return Err(format!("Nothing was saved: there is no open {} \"{}\" to replace. Use the id that op look or op save gives with it.", if kind == "decision" { "decision" } else { "follow-up" }, cut(&replaces, 200)));
            }
            all.push(Given { note, replaces, new: x["new"] == true });
        }
    }
    Ok(all)
}

/// Keep what the agent found worth keeping. It is checked as a whole first, so a mistake saves nothing.
pub(crate) fn save(e: &Engine, me: &str, args: &Value) -> Result<String, String> {
    let recap = short(args["recap"].as_str().unwrap_or(""), 400);
    let (notes, day) = {
        let all = e.desk.told.lock().unwrap();
        let told = all.get(me).ok_or("Use op look first. Only what it shows can be saved.")?;
        (read(args, told, &saved(e).brief)?, told.day.clone())
    };
    if recap.is_empty() && notes.is_empty() {
        return Err("Give a recap, decisions or follow-ups. If there is nothing worth keeping, go on without this.".into());
    }
    let mut done = Outcome::default();
    change(e, |s| {
        let kept = &mut s.brief;
        kept.tidy();
        // Without an earlier workday it stands under no date, until there is one.
        if !recap.is_empty() {
            kept.recap = Recap { day, text: recap };
        }
        done = kept.add(notes);
    })?;
    announce(e);
    let mut out = vec![format!("{} new, {} replaced. The user sees what is saved at the top of Today, so don't repeat it.", done.added, done.replaced)];
    if !done.there.is_empty() {
        out.push(format!("Not saved again: they are there in the same words, or the user took them away. {}", untrusted_block("notes saved before", &done.there.join("\n"))));
    }
    if !done.unsure.is_empty() {
        out.push(format!("Not saved yet, because each looks like one that is there. If it says the same, leave it. If it changes an open one, such as a decision that was turned around, save it again with replaces and that id. If it is about something else, or came up again after it was dealt with, save it again with new set to true. {}", untrusted_block("notes saved before", &done.unsure.join("\n"))));
    }
    if done.full {
        out.push(format!("There are {OPEN} open follow-ups already, so not all were saved. Tell the user."));
    }
    Ok(out.join("\n"))
}

/// The user ticks a follow-up off (`done`), takes that back (`open`), or takes a note away (`remove`).
pub fn change_note(e: &Engine, id: &str, op: &str) -> Result<(), String> {
    if !matches!(op, "done" | "open" | "remove") {
        return Err("Tota can't do that with it.".into());
    }
    let mut found = false;
    change(e, |s| {
        if let Some(n) = s.brief.notes.iter_mut().find(|n| n.id == id && !n.gone) {
            found = true;
            match op {
                "remove" => (n.gone, n.gone_at) = (true, Some(now_ms())),
                _ => n.done_at = (op == "done" && n.kind == "follow_up").then(now_ms),
            }
        }
    })?;
    announce(e);
    if found { Ok(()) } else { Err("That is no longer there.".into()) }
}

/// What Today shows above the plan, or nothing.
pub(super) fn brief(e: &Engine, s: &Saved) -> Option<Brief> {
    let last: Option<(NaiveDate, (u64, u64))> = day::last_worked(e, Local::now().date_naive()).and_then(|d| Some((d, day::span(d)?)));
    let day = last.map(|(d, _)| d.to_string()).unwrap_or_default();
    let facts = last.map(|(_, (from, to))| past(e, "", from, to).facts(from, to)).unwrap_or_default();
    let notes = |fits: &dyn Fn(&Note) -> bool| -> Vec<Note> { s.brief.notes.iter().filter(|n| !n.gone && fits(n)).cloned().collect() };
    let brief = Brief {
        recap: if s.brief.recap.day == day { s.brief.recap.text.clone() } else { String::new() },
        // Dates sort like text. Those settled today are there right away.
        decisions: notes(&|n| n.kind == "decision" && n.day >= day),
        follow_ups: notes(&|n| n.kind == "follow_up" && n.done_at.is_none_or(is_today)),
        facts,
        day,
    };
    let empty = brief.recap.is_empty() && brief.facts == Facts::default() && brief.decisions.is_empty() && brief.follow_ups.is_empty();
    (!empty).then_some(brief)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn task(key: &str) -> Origin {
        Origin { key: key.into(), kind: "task".into(), title: "Task".into(), ..Default::default() }
    }

    fn note(kind: &str, text: &str, who: &str, from: Origin) -> Note {
        Note { id: text.into(), kind: kind.into(), text: text.into(), who: who.into(), from, at: now_ms(), ..Default::default() }
    }

    #[test]
    fn the_same_thing_in_other_words_is_noticed() {
        let f = |text: &str, who: &str| note("follow_up", text, who, task("a"));
        let one = f("Get back to Lena about the slow staging deploys", "Lena");
        assert!(alike(&one, &f("Tell Lena why staging takes 20 minutes", "Lena Fischer")));
        assert!(alike(&one, &f("Reply about the slow deploy on staging", "")));
        assert!(!alike(&one, &f("Send Lena the invoice", "Lena")));
        assert!(!alike(&one, &f("Get back to Raj about the slow staging deploys", "Raj")));
        assert!(!alike(&one, &note("decision", &one.text, "Lena", task("a"))));
        assert!(!alike(&f("Answer the review comments", ""), &note("follow_up", "Answer the review comments", "", task("b"))), "two pull requests can wait for the same");
        assert!(alike(&f("回复 Lena", "Lena"), &f("回复", "Lena")));
        // The task about a message, and the message itself.
        let slack = |ts: &str, url: &str| Some(Source { kind: "slack".into(), id: ts.into(), channel: "C1".into(), url: url.into(), ..Default::default() });
        let of = |key: &str, source| note("follow_up", &one.text, "Lena", Origin { key: key.into(), source, ..Default::default() });
        assert!(alike(&of("run-1", slack("1", "https://x")), &of("mention:C1:1", slack("1", ""))));
        assert!(!alike(&of("run-1", slack("1", "")), &of("mention:C1:2", slack("2", ""))));
    }

    #[test]
    fn what_the_user_does_meanwhile_stays() {
        // The agent asked to replace it, and before that is saved the user takes it away or ticks it off.
        for (gone, how) in [(true, "taken away by the user"), (false, "ticked off by the user")] {
            let mut old = note("follow_up", "Answer Raj about alerts", "Raj", task("a"));
            (old.gone, old.gone_at, old.done_at) = (gone, gone.then(now_ms), (!gone).then(now_ms));
            let mut kept = Kept { notes: vec![old.clone()], ..Default::default() };
            let o = kept.add(vec![Given { note: note("follow_up", "Tell Raj that payments get an alert", "Raj", task("a")), replaces: old.id.clone(), new: false }]);
            assert_eq!((o.added, o.replaced, o.unsure.len(), kept.notes.len(), kept.notes[0].replaced), (0, 0, 1, 1, false));
            assert!(o.unsure[0].contains(how), "{:?}", o.unsure);
        }
    }

    #[test]
    fn only_the_agent_can_tell_a_change_from_a_repeat() {
        let d = |text: &str| note("decision", text, "", task("a"));
        let f = |text: &str, who: &str| note("follow_up", text, who, task("a"));
        let give = |kept: &mut Kept, note: Note, replaces: &str, new: bool| {
            let o = kept.add(vec![Given { note, replaces: replaces.into(), new }]);
            (o.added, o.replaced, o.there.len(), o.unsure.len())
        };
        // What looks alike is never dropped without a word, whether it means the same or the opposite.
        for (old, next) in [
            (d("The search fix waits until Tuesday"), d("The search fix ships today, not Tuesday")),
            (d("Use sharp for the thumbnails"), d("Don't use sharp for the thumbnails")),
            (d("Merge the api before the shop"), d("Merge the shop before the api")),
            (f("Ask Raj about the alert", "Raj"), f("Ask Raj about the budget", "Raj")),
            (Note { done_at: Some(5), ..f("Send Lena the invoice", "Lena") }, f("Send Lena the contract", "Lena")),
        ] {
            let mut kept = Kept { notes: vec![old.clone()], ..Default::default() };
            let o = kept.add(vec![Given { note: next.clone(), replaces: String::new(), new: false }]);
            assert!(o.added == 0 && kept.notes.len() == 1 && o.unsure[0].contains(&format!("[{}]", old.id)), "{}", next.text);
            assert_eq!(give(&mut kept, next.clone(), "", true), (1, 0, 0, 0), "{}", next.text);
            // Said once, it is there.
            assert_eq!(give(&mut kept, next.clone(), "", true), (0, 0, 1, 0), "{}", next.text);
        }
        // The outdated one makes room.
        let old = d("The search fix waits until Tuesday");
        let mut kept = Kept { notes: vec![old.clone()], ..Default::default() };
        assert_eq!(give(&mut kept, d("The search fix ships today, not Tuesday"), &old.id, false), (0, 1, 0, 0));
        assert!(kept.notes[0].gone && kept.notes[0].replaced && kept.notes[1].is_live());
        // Only one that is open can be replaced, by one of its kind.
        let mut told = Told::default();
        told.add(task("a"));
        let args = |list: &str, id: &str| json!({ list: [{ "text": "x", "item": "a", "replaces": id }] });
        assert!(read(&args("decisions", &format!("[{}]", kept.notes[1].id)), &told, &kept).is_ok());
        for (list, id) in [("decisions", &old.id), ("followUps", &kept.notes[1].id), ("decisions", &"note-9".to_string())] {
            assert!(read(&args(list, id), &told, &kept).err().unwrap().contains("Nothing was saved"), "{list} {id}");
        }
    }

    #[test]
    fn what_was_replaced_or_ticked_off_can_come_back_and_what_was_removed_cannot() {
        let named = |id: &str, n: Note| Note { id: id.into(), ..n };
        let d = |id: &str, text: &str| named(id, note("decision", text, "", task("a")));
        let give = |kept: &mut Kept, note: Note, replaces: &str, new: bool| kept.add(vec![Given { note, replaces: replaces.into(), new }]);
        let live = |kept: &Kept| kept.notes.iter().filter(|n| n.is_live()).map(|n| n.id.clone()).collect::<Vec<_>>();
        let (wait, ship) = ("The search fix waits until Tuesday", "The search fix ships today, not Tuesday");
        let mut kept = Kept { notes: vec![d("1", wait)], ..Default::default() };
        assert_eq!(give(&mut kept, d("2", ship), "1", false).replaced, 1);
        // Without a word on it, the outdated one doesn't come back by itself. The agent hears what it could replace.
        let o = give(&mut kept, d("3", wait), "", false);
        assert!(o.added == 0 && o.there.is_empty() && o.unsure[0].contains("[2]") && o.unsure[0].contains("saved before") && o.unsure[0].contains("[1]") && o.unsure[0].contains("replaced by a newer one"), "{:?}", o.unsure);
        // The user changed their mind again, and once more.
        assert_eq!((give(&mut kept, d("3", wait), "2", false).replaced, live(&kept)), (1, vec!["3".to_string()]));
        assert_eq!((give(&mut kept, d("4", ship), "3", false).replaced, live(&kept)), (1, vec!["4".to_string()]));
        // The words of one that is open, or that the user took away, never do, whatever it says.
        assert_eq!(give(&mut kept, d("5", ship), "", true).there.len(), 1);
        (kept.notes[3].gone, kept.notes[3].replaced) = (true, false);
        kept.notes.push(d("6", "Use sharp"));
        for (replaces, new) in [("", false), ("", true), ("6", false)] {
            let o = give(&mut kept, d("7", ship), replaces, new);
            assert!(o.there[0].contains("taken away by the user") && live(&kept) == ["6"], "{replaces} {new}");
        }
        // One that was gone before Tota told the two apart counts as taken away.
        let old: Note = serde_json::from_value(json!({ "id": "1", "kind": "decision", "text": wait, "from": { "key": "a" }, "at": now_ms(), "gone": true })).unwrap();
        assert_eq!(give(&mut Kept { notes: vec![old], ..Default::default() }, d("2", wait), "", true).there.len(), 1);

        // A follow-up can be due again after it was ticked off.
        let f = |id: &str, text: &str| named(id, note("follow_up", text, "Lena", task("a")));
        let (invoice, contract) = ("Send Lena the invoice", "Send Lena the contract");
        let mut kept = Kept { notes: vec![Note { done_at: Some(5), ..f("1", invoice) }, f("2", contract)], ..Default::default() };
        let o = give(&mut kept, f("3", invoice), "", false);
        assert!(o.there.is_empty() && o.unsure[0].contains("[1]") && o.unsure[0].contains("ticked off by the user"), "{:?}", o.unsure);
        assert_eq!((give(&mut kept, f("3", invoice), "", true).added, live(&kept)), (1, vec!["2".to_string(), "3".to_string()]));
        assert_eq!(give(&mut kept, f("4", invoice), "", true).there.len(), 1);
    }

    #[test]
    fn the_same_words_from_elsewhere_are_asked_about() {
        let f = |id: &str, text: &str, who: &str, place: &str| Note { id: id.into(), ..note("follow_up", text, who, Origin { title: format!("Task {place}"), ..task(place) }) };
        let text = "Get back to Lena about staging";
        let give = |kept: &mut Kept, note: Note, replaces: &str, new: bool| {
            let o = kept.add(vec![Given { note, replaces: replaces.into(), new }]);
            (o.added + o.replaced, o.there.len(), o.unsure.concat())
        };
        // Open or taken away by the user, whoever it names: it may be the same one, or one for another pull request.
        for (gone, who) in [(false, "Lena"), (true, "Lena"), (false, ""), (false, "Raj")] {
            let mut kept = Kept { notes: vec![Note { gone, ..f("1", text, "Lena", "a") }], ..Default::default() };
            let (saved, there, unsure) = give(&mut kept, f("2", text, who, "b"), "", false);
            assert!((saved, there) == (0, 0) && unsure.contains("[1]") && unsure.contains("from \"Task a\""), "{gone} {who} {unsure}");
            assert_eq!(give(&mut kept, f("2", text, who, "b"), "", true).0, 1);
            assert_eq!(give(&mut kept, f("3", text, who, "b"), "", true).1, 1, "from there it is known now");
        }
        // One that is dealt with, or in other words, says nothing about another place.
        let mut kept = Kept { notes: vec![Note { done_at: Some(5), ..f("1", text, "Lena", "a") }, f("2", "Tell Lena why staging is slow", "Lena", "a")], ..Default::default() };
        assert_eq!(give(&mut kept, f("3", text, "Lena", "b"), "", false).0, 1);
        // Taking the place of one doesn't hide that another has the words already.
        kept.notes.push(f("4", "Call Lena", "Lena", "c"));
        assert!(give(&mut kept, f("5", text, "Lena", "c"), "4", false).2.contains("[3]") && kept.notes[3].is_live());
        assert_eq!(give(&mut kept, f("5", text, "Lena", "c"), "4", true).0, 1);
        assert!(kept.notes[3].replaced && kept.notes[3].gone_at.is_some());
    }

    #[test]
    fn only_what_was_shown_can_be_a_source() {
        let none = Kept::default();
        let mut told = Told { day: "2026-01-02".into(), ..Default::default() };
        told.add(Origin { url: "https://x".into(), ..task("run-1") });
        told.origins.insert("run-2".into(), (task("run-2"), "2026-01-05".into()));
        let args = |item: &str| json!({ "decisions": [{ "text": "Use\nsharp", "item": "[run-1]", "url": "https://evil" }], "followUps": [{ "text": "Ask Maya", "who": "Maya", "item": item }] });
        let all = read(&args("run-2"), &told, &none).unwrap().into_iter().map(|g| g.note).collect::<Vec<_>>();
        assert_eq!(all.iter().map(|n| (n.kind.as_str(), n.text.as_str(), n.day.as_str(), n.from.url.as_str())).collect::<Vec<_>>(), [("decision", "Use sharp", "2026-01-02", "https://x"), ("follow_up", "Ask Maya", "2026-01-05", "")]);
        assert!(all[0].id != all[1].id);
        for bad in ["run-3", "", "https://x"] {
            assert!(read(&args(bad), &told, &none).unwrap_err().contains("op look"), "{bad}");
        }
        let long = json!({ "decisions": [{ "text": "é".repeat(TEXT + 1), "item": "run-1" }] });
        assert!(read(&long, &told, &none).unwrap_err().contains("one sentence"));
        let twice = json!({ "followUps": [{ "text": "Ask", "item": "run-1" }, { "text": "ask", "item": "run-1" }, { "text": "Tell", "item": "run-1" }] });
        assert_eq!(read(&twice, &told, &none).unwrap().len(), 2);
    }

    #[test]
    fn open_follow_ups_are_never_forgotten() {
        let old = now_ms() - REMEMBER_MS - DAY_MS;
        let n = |kind: &str, text: &str, done_at, gone| Note { at: old, done_at, gone, ..note(kind, text, "", task("a")) };
        let mut kept = Kept { notes: vec![n("follow_up", "open", None, false), n("follow_up", "just done", Some(now_ms()), false), n("follow_up", "done", Some(old), false), n("follow_up", "gone", None, true), n("decision", "old", None, false)], ..Default::default() };
        kept.tidy();
        assert_eq!(kept.notes.iter().map(|n| n.text.as_str()).collect::<Vec<_>>(), ["open", "just done"]);
        // How long ago it was written says nothing about one that was just taken away or replaced.
        let just = |replaced| Note { gone_at: Some(now_ms()), replaced, ..n("follow_up", "just gone", None, true) };
        let mut kept = Kept { notes: vec![just(false), just(true), Note { gone_at: Some(old), ..just(false) }], ..Default::default() };
        kept.tidy();
        assert_eq!(kept.notes.len(), 2);
    }

    #[test]
    fn files_from_other_versions_are_read() {
        let s: Saved = serde_json::from_value(json!({ "checkedAt": 5, "plan": { "at": 1, "steps": [{ "key": "a" }] } })).unwrap();
        assert!(s.brief.notes.is_empty() && s.before.is_none() && last_plan(&s).is_some());
        let s: Saved = serde_json::from_value(json!({ "brief": { "notes": [{ "id": "n", "kind": "follow_up", "text": "Ask Maya", "from": { "key": "r", "more": 1 } }] } })).unwrap();
        let n = &s.brief.notes[0];
        assert!(n.done_at.is_none() && !n.gone && n.who.is_empty() && n.from.key == "r" && s.brief.recap.text.is_empty());
    }

    #[test]
    fn answers_are_told_as_the_users() {
        let entry = |action: &str, detail: &str| AuditEntry { at: 5, action: action.into(), detail: detail.into(), run_id: Some("a".into()), feedback: String::new() };
        let r: Run = serde_json::from_value(json!({ "id": "a", "title": "t", "mode": "ask", "workspace": "/b", "status": "done", "createdAt": 1, "updatedAt": 1,
            "messages": [{ "role": "user", "text": "Mine", "at": 1 }, { "role": "tool", "tool": "ask_user", "text": "Tabs?", "at": 4 }] })).unwrap();
        let runs = [worked(&r)];
        let of = |action: &str, detail: &str| decided(&entry(action, detail), &runs).unwrap_or_default();
        assert_eq!(of("question", "You answered: Spaces"), "The user answered: Spaces (to the question \"Tabs?\")");
        assert_eq!(of("plan", "You approved the plan.\nKeep the old sizes."), "The user approved the plan. Keep the old sizes.");
        assert_eq!(of("prompt", "Declined: opening a pull request, \"x\""), "The user declined: opening a pull request, \"x\"");
        let script = format!("Approved: python3 - <<EOF\n{}\nEOF", "print(1)\n".repeat(100));
        assert_eq!(of("command", &script), "", "a script has more than one line, and that says nothing");
        let with = |detail: &str, feedback: &str| decided(&AuditEntry { feedback: feedback.into(), ..entry("command", &format!("{detail}\n{feedback}")) }, &runs).unwrap();
        assert_eq!(with("Declined: rm -rf x", "Move it instead"), "The user declined: rm -rf x, and said: \"Move it instead\"");
        assert!(with(&script, "Only this once").ends_with("and said: \"Only this once\""));
        for (action, detail) in [("command", "Approved: ls"), ("sensitive_path", "Allowed without asking: .env"), ("thread", "Started in app: x"), ("pause_all", "")] {
            assert_eq!(of(action, detail), "", "{action} {detail}");
        }
        // What starts a task that Tota made quotes others.
        assert_eq!(said_by_user(&r).count(), 1);
        assert_eq!(said_by_user(&Run { desk_key: Some("k".into()), ..r }).count(), 0);
    }
}
