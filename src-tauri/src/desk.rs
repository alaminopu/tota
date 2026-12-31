//! The desk: the user's own work from every connected tool, across all their
//! projects, and the tasks Tota starts for it by itself.

pub mod brief;

use crate::engine::{Engine, StartRequest, untrusted_block};
use crate::git::base_name;
use crate::gitlab;
use crate::integrations as api;
use crate::store::{Config, Level, Onto, Paths, Run, Source, Status, load, save};
use crate::util::{is_today, now_ms, truncate};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// A review is given some time to arrive as a whole.
const COMMENTS_WAIT_MS: u64 = 120_000;
/// Two agents could go on answering each other.
const MAX_ROUNDS: u32 = 5;
/// How many started and dismissed items to remember.
const REMEMBER: usize = 2000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DeskItem {
    /// Stable across refreshes.
    pub key: String,
    /// review: someone waits for the user's review. pr: the user's own open
    /// pull request. issue: assigned to the user. mention: Slack.
    /// message: a direct message, or a reply in a thread the user wrote in. It is only listed.
    pub kind: String,
    pub title: String,
    /// A short plain-text excerpt: the issue's description or the message.
    pub detail: String,
    pub who: String,
    pub url: String,
    pub source: Source,
    /// The project it belongs to. Empty when Tota can't tell.
    pub workspace: String,
    /// Last activity, in milliseconds.
    pub at: u64,
    /// Pull requests: pass | fail | pending | none.
    pub checks: String,
    /// Pull requests: APPROVED | CHANGES_REQUESTED | REVIEW_REQUIRED | "".
    pub review: String,
    pub is_draft: bool,
    /// The user's own pull requests: review comments that wait for an answer.
    pub comments: u32,
    /// Issues: Linear's 0 (none), 1 (urgent) to 4 (low).
    pub priority: i64,
    /// Issues: the state's name. Pull requests: the branch.
    pub state: String,
    pub additions: u64,
    pub deletions: u64,
    /// The newest task for this item.
    pub run_id: Option<String>,
    /// Why nothing was started by itself, if something should have been.
    pub held: Option<String>,
    pub dismissed: bool,
    /// Pull requests: the author is in one of the user's teams.
    pub team: bool,
    /// Reviews: asked of one of the user's teams, not of the user by name.
    pub via_team: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DeskError {
    /// github | gitlab | linear | jira | sentry | slack
    pub source: String,
    pub message: String,
}

/// The order an agent put the user's day in, at the top of Today until the day is over.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Plan {
    pub at: u64,
    /// The task that made it.
    pub run_id: String,
    pub intro: String,
    pub steps: Vec<PlanStep>,
}

/// As it was then, because what is done leaves the desk.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlanStep {
    /// A desk item's key, or a task's id.
    pub key: String,
    /// Like a desk item's, or `task`.
    pub kind: String,
    pub title: String,
    pub why: String,
    pub url: String,
    pub workspace: String,
    pub source: Option<Source>,
}

/// Sent to the app as `tota:desk` whenever it changes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Desk {
    pub checked_at: u64,
    pub items: Vec<DeskItem>,
    pub errors: Vec<DeskError>,
    /// Tasks started by themselves today.
    pub started_today: u32,
    /// Every other open pull request. Only to look at: nothing is ever started for these by itself.
    pub open: Vec<DeskItem>,
    /// Why nothing can be told to be the team's.
    pub team_note: String,
    /// Today's, if one was made.
    pub plan: Option<Plan>,
    /// The last day the user worked, and what is left from it.
    pub brief: Option<brief::Brief>,
}

/// An item as its service gave it, with what the agent needs to work on it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Found {
    pub(crate) item: DeskItem,
    /// What was asked: `linear`, `jira`, `sentry`, `slack`, or a project's folder for GitHub and GitLab.
    place: String,
    /// The whole description or message.
    text: String,
    /// Pull requests: the newest commit.
    head: String,
    /// Pull requests: the branch is in another repository.
    fork: bool,
    /// The user's own pull requests: what reviewers wait for, the id of each, and when the newest was said.
    asked: String,
    asked_ids: Vec<String>,
    asked_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Started {
    at: u64,
    head: String,
    /// The review comments it was given.
    asked_ids: Vec<String>,
    /// How often it took up comments by itself since the user last did.
    rounds: u32,
}

/// Kept in `desk.json`, so the desk is there right at launch.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    checked_at: u64,
    found: Vec<Found>,
    errors: Vec<DeskError>,
    /// The open pull requests of each project.
    open: BTreeMap<String, Vec<DeskItem>>,
    team: api::Team,
    /// Items that got a task, by key. Written before the task starts.
    started: BTreeMap<String, Started>,
    plan: Option<Plan>,
    /// The last plan from a day before that one.
    before: Option<Plan>,
    brief: brief::Kept,
    /// The item's last activity when the user put it away.
    dismissed: BTreeMap<String, u64>,
    /// Why the last attempt to start an item failed.
    failed: BTreeMap<String, String>,
}

pub(crate) struct State {
    collecting: tokio::sync::Mutex<()>,
    /// Held from checking whether an item has a task until it has one.
    starting: tokio::sync::Mutex<()>,
    saved: Mutex<Saved>,
    /// What the app was last sent.
    shown: Mutex<Value>,
    /// What each task has seen of the day.
    told: Mutex<HashMap<String, brief::Told>>,
    team: api::TeamCache,
}

impl State {
    pub fn load(paths: &Paths) -> Self {
        State {
            collecting: Default::default(),
            starting: Default::default(),
            saved: Mutex::new(load(&paths.desk()).unwrap_or_default()),
            shown: Default::default(),
            told: Default::default(),
            team: Default::default(),
        }
    }
    pub fn team(&self) -> &api::TeamCache {
        &self.team
    }
}

/// What one service answered for one place.
struct Batch {
    source: &'static str,
    place: String,
    result: Result<Vec<Found>, String>,
}

fn saved(e: &Engine) -> Saved {
    e.desk.saved.lock().unwrap().clone()
}

fn change(e: &Engine, f: impl FnOnce(&mut Saved)) -> Result<(), String> {
    let mut guard = e.desk.saved.lock().unwrap();
    let mut next = guard.clone();
    f(&mut next);
    save(&e.paths.desk(), &next, true)?;
    *guard = next;
    Ok(())
}

pub fn current(e: &Engine) -> Desk {
    let now = Now::new(e);
    let s = saved(e);
    let items: Vec<DeskItem> = s.found.iter().map(|f| now.show(&s, f)).collect();
    let mut seen: HashSet<&str> = items.iter().map(|i| i.url.as_str()).collect();
    let mut open: Vec<DeskItem> = s.open.values().flatten().filter(|i| seen.insert(&i.url)).cloned().collect();
    open.iter_mut().for_each(|i| i.team = of_team(&s.team, i));
    open.sort_by_key(|i| std::cmp::Reverse(i.at));
    let brief = brief::brief(e, &s);
    Desk { checked_at: s.checked_at, items, errors: s.errors, started_today: now.started_today, open, brief, team_note: s.team.note, plan: s.plan.filter(|p| is_today(p.at)) }
}

/// GitLab has no teams, so there everyone else is one. It already said so of those only to look at.
fn of_team(team: &api::Team, i: &DeskItem) -> bool {
    match i.source.kind.as_str() {
        "github" => team.has(&i.who),
        "gitlab" => if i.kind == "open" { i.team } else { i.kind != "pr" },
        _ => false,
    }
}

/// Tell the app, if there is something new to see.
fn announce(e: &Engine) {
    let desk = json!(current(e));
    let mut visible = desk.clone();
    visible["checkedAt"] = Value::Null;
    let mut shown = e.desk.shown.lock().unwrap();
    if *shown != visible {
        *shown = visible;
        e.emit("tota:desk", desk);
    }
}

/// The settings and tasks at one moment, to judge items by.
struct Now<'a> {
    e: &'a Engine,
    cfg: Config,
    /// Newest first.
    runs: Vec<Run>,
    started_today: u32,
}

impl<'a> Now<'a> {
    fn new(e: &'a Engine) -> Self {
        let cfg = e.config();
        let runs = e.list_runs();
        let started_today = runs.iter().filter(|r| r.desk_key.is_some() && is_today(r.created_at)).count() as u32;
        Now { e, cfg, runs, started_today }
    }

    /// Why this can't start by itself now. Money only counts for a model that is billed.
    fn limit(&self, s: &Saved, f: &Found) -> Option<String> {
        let goes_on = f.item.kind == "pr" && !fails(f, &self.runs, s.started.get(&f.item.key));
        let can = match behind(&self.runs, f).filter(|_| goes_on) {
            Some(r) => self.e.check_task(&r.id),
            None => self.e.check_can_run_in(&workspace(&self.cfg, f)),
        };
        let cap = self.cfg.desk.per_day;
        can.err().or_else(|| {
            let tasks = if cap == 1 { "task" } else { "tasks" };
            (self.started_today >= cap).then(|| format!("Today's limit of {cap} {tasks} is used up. You can still start this one yourself."))
        })
    }

    fn show(&self, s: &Saved, f: &Found) -> DeskItem {
        let mut item = f.item.clone();
        item.workspace = workspace(&self.cfg, f);
        item.run_id = run_for(&self.runs, f).map(|r| r.id.clone());
        item.dismissed = is_dismissed(s, f);
        if !unanswered(f, s.started.get(&f.item.key)) {
            item.comments = 0;
        }
        item.team = of_team(&s.team, &item);
        item.held = self.should_start(s, f).then(|| self.why_not(s, f)).flatten();
        item
    }

    fn should_start(&self, s: &Saved, f: &Found) -> bool {
        self.cfg.desk.on && level(&self.cfg, f) != Level::Off && !is_dismissed(s, f) && is_due(f, &self.runs, s.started.get(&f.item.key))
    }

    fn worn_out(&self, s: &Saved, f: &Found) -> bool {
        let before = s.started.get(&f.item.key);
        !fails(f, &self.runs, before) && before.is_some_and(|b| b.rounds >= MAX_ROUNDS)
    }

    fn why_not(&self, s: &Saved, f: &Found) -> Option<String> {
        if workspace(&self.cfg, f).is_empty() {
            return Some(format!("Choose a project for {}", team(f)));
        }
        if self.worn_out(s, f) {
            return Some(format!("Tota took up comments on this {MAX_ROUNDS} times. Have a look, and start it again if you want."));
        }
        self.limit(s, f).or_else(|| s.failed.get(&f.item.key).cloned())
    }
}

/// What the settings call this kind of work.
fn kind_of(f: &Found) -> &'static str {
    match f.item.kind.as_str() {
        "review" => "reviews",
        "mention" | "message" => "mentions",
        "issue" => "issues",
        "error" => "errors",
        _ => "ownPrs",
    }
}

fn is_dismissed(s: &Saved, f: &Found) -> bool {
    s.dismissed.get(&f.item.key).is_some_and(|at| f.item.at <= *at)
}

fn level(cfg: &Config, f: &Found) -> Level {
    let levels = cfg.levels_for(&workspace(cfg, f));
    match f.item.kind.as_str() {
        "review" => levels.reviews,
        "mention" => levels.mentions,
        "pr" => levels.own_prs,
        "issue" => levels.issues,
        "error" => levels.errors.unwrap_or_default(),
        _ => Level::Off,
    }
}

/// Work with someone waiting comes first.
fn rank(f: &Found) -> usize {
    ["review", "mention", "error", "pr", "issue"].iter().position(|k| *k == f.item.kind).unwrap_or(5)
}

/// Whether an item still needs a task, going by what was started before.
fn is_due(f: &Found, runs: &[Run], before: Option<&Started>) -> bool {
    let run = run_for(runs, f);
    if run.is_some_and(Run::active) {
        return false;
    }
    if f.item.kind == "pr" {
        // Its own task sees to it.
        if runs.iter().any(|r| r.care && r.pr.as_ref().is_some_and(|p| p.url == f.item.url)) {
            return false;
        }
        // While a change waits for the user, more comments only join the next round.
        let settled = now_ms().saturating_sub(f.asked_at) >= COMMENTS_WAIT_MS && run.is_none_or(|r| r.status != Status::Review);
        return fails(f, runs, before) || (unanswered(f, before) && settled);
    }
    // It may have read a newer commit than the one it was started for. That counts once it has reported.
    let read = run.filter(|r| r.report.is_some()).and_then(|r| r.reviewed_sha.as_ref()) == Some(&f.head);
    let new_commit = !read && before.is_some_and(|b| b.head != f.head);
    match f.item.kind.as_str() {
        "review" => new_commit || (before.is_none() && run.is_none()),
        _ => before.is_none() && run.is_none(),
    }
}

/// The checks of the user's own pull request fail on a commit no task has looked at.
/// Only a task on Autopilot follows the checks of what it published. One that tried and gave up leaves that commit to the user.
fn fails(f: &Found, runs: &[Run], before: Option<&Started>) -> bool {
    let new = before.is_none_or(|b| b.head != f.head);
    f.item.kind == "pr" && f.item.checks == "fail" && new && !runs.iter().any(|r| (r.on_autopilot() && opened(r, f)) || ((r.on_autopilot() || r.auto_rounds > 0) && published(r, f)))
}

/// Reviewers said something on the user's own pull request since a task last looked.
fn unanswered(f: &Found, before: Option<&Started>) -> bool {
    f.asked_ids.iter().any(|id| before.is_none_or(|b| !b.asked_ids.contains(id)))
}

/// The task whose work is the pull request's newest commit, to go on with.
fn behind<'a>(runs: &'a [Run], f: &Found) -> Option<&'a Run> {
    runs.iter().find(|r| r.edits() && r.published_sha.as_ref() == Some(&f.head) && r.pr.as_ref().is_some_and(|p| p.url == f.item.url && p.state == "OPEN"))
}

/// This task published the pull request, and looks after it.
fn opened(r: &Run, f: &Found) -> bool {
    r.onto.is_none() && f.item.kind == "pr" && r.pr.as_ref().is_some_and(|p| p.url == f.item.url)
}

/// The pull request's newest commit is this task's.
fn published(r: &Run, f: &Found) -> bool {
    r.published_sha.as_ref() == Some(&f.head) && r.pr.as_ref().is_some_and(|p| p.url == f.item.url)
}

/// The newest task for an item. `runs` has the newest first.
fn run_for<'a>(runs: &'a [Run], f: &Found) -> Option<&'a Run> {
    runs.iter().find(|r| r.desk_key.as_ref() == Some(&f.item.key) || opened(r, f) || also_fixes(r, f) || r.source.as_ref().is_some_and(|s| same_source(s, &r.workspace, &f.item)))
}

/// A task about another error found that this one has the same cause. That counts while its change is made, waits for
/// the user or is on its way. One that came to nothing leaves the error to be looked at.
fn also_fixes(r: &Run, f: &Found) -> bool {
    let kept = r.pr.as_ref().map_or(r.status == Status::Done && r.outcome.as_deref().is_some_and(|o| o != "discarded"), |p| p.state != "CLOSED");
    let counts = r.active() || r.status == Status::Review || kept;
    let named = || r.evidence.as_ref().is_some_and(|e| e["alsoFixes"].as_array().is_some_and(|a| a.iter().any(|l| *l == f.item.source.label.as_str())));
    counts && f.item.kind == "error" && r.source.as_ref().is_some_and(|s| s.kind == "sentry") && named()
}

/// Errors often share a cause. One after the other, the next task sees what the one before it fixed.
/// A plan can wait for the user for days, and nothing is fixed before, so that holds nothing up.
fn queues(f: &Found, runs: &[Run], place: &str) -> bool {
    f.item.kind == "error" && runs.iter().any(|r| r.active() && !r.gates.iter().any(|g| g.kind == "plan") && r.workspace == place && r.source.as_ref().is_some_and(|s| s.kind == "sentry"))
}

/// Of what the agent says it fixed too, only errors it was told about. The desk may have moved on since.
pub fn keep_known(r: &Run, evidence: &mut Value) {
    if let Some(named) = evidence["alsoFixes"].as_array() {
        let shown = |l: &str| !l.is_empty() && r.messages.iter().any(|m| m.role == "user" && m.text.contains(&format!("- error {l}: ")));
        let known: Vec<Value> = named.iter().filter(|l| l.as_str().is_some_and(shown)).cloned().collect();
        evidence["alsoFixes"] = json!(known);
    }
}

fn same_source(s: &Source, workspace: &str, item: &DeskItem) -> bool {
    let i = &item.source;
    if s.kind != i.kind || s.id != i.id {
        return false;
    }
    match s.kind.as_str() {
        // PR numbers repeat across repositories.
        "github" | "gitlab" if s.url.is_empty() => workspace == item.workspace,
        "github" | "gitlab" => s.url == i.url,
        "slack" => s.channel == i.channel,
        _ => true,
    }
}

/// `ENG` for ENG-103, or `Slack`.
fn team(f: &Found) -> &str {
    match f.item.source.kind.as_str() {
        "sentry" => f.item.source.label.rsplit_once('-').map_or("Sentry", |(p, _)| p),
        "linear" | "jira" => f.item.source.label.split('-').next().unwrap_or_default(),
        _ => "Slack",
    }
}

fn workspace(cfg: &Config, f: &Found) -> String {
    let s = &f.item.source;
    if s.is_pull() {
        return f.item.workspace.clone();
    }
    if let Some(p) = cfg.project_for(&s.kind, &s.label) {
        return p.clone();
    }
    match projects(cfg).as_slice() {
        [only] => only.clone(),
        _ => String::new(),
    }
}

fn projects(cfg: &Config) -> Vec<String> {
    let mut seen = HashSet::new();
    cfg.recent_workspaces.iter().filter(|w| !w.is_empty() && seen.insert(*w)).cloned().collect()
}

// ---- collecting ----------------------------------------------------------

/// Look at every service again, then start what the settings allow.
pub async fn refresh(e: &Arc<Engine>) {
    let _one = e.desk.collecting.lock().await;
    let (mut batches, linear, jira, [taken, free], slack) = tokio::join!(pulls(e), linear(e), jira(e), sentry(e), slack(e));
    let (open, team) = open_pulls(e).await;
    batches.extend([linear, jira, taken, free, slack]);
    let runs = e.list_runs();
    if let Err(why) = change(e, |s| {
        s.take(batches, &runs);
        // Where they could not be read, the last ones stay.
        s.open = open.into_iter().filter_map(|(place, all)| Some((place.clone(), all.or_else(|| s.open.remove(&place))?))).collect();
        let known = std::mem::take(&mut s.team.members);
        s.team = team;
        if s.team.failed && s.team.members.is_empty() {
            s.team.members = known;
        }
    }) {
        eprintln!("tota: {why}");
    }
    announce(e);
    start_due(e).await;
}

pub async fn tick(e: &Arc<Engine>) {
    // A look that is still going on is recent enough.
    let idle = e.desk.collecting.try_lock().is_ok();
    if idle && !e.paused() {
        refresh(e).await;
    }
}

impl Saved {
    fn take(&mut self, batches: Vec<Batch>, runs: &[Run]) {
        let old = std::mem::take(&mut self.found);
        let mut errors: Vec<DeskError> = vec![];
        let mut kept = vec![];
        for b in batches {
            match b.result {
                Ok(items) => self.found.extend(items),
                Err(message) => {
                    kept.extend(old.iter().filter(|f| f.place == b.place).cloned());
                    // Without a connection every project says the same.
                    if !errors.iter().any(|x| x.source == b.source && x.message == message) {
                        errors.push(DeskError { source: b.source.into(), message });
                    }
                }
            }
        }
        self.found.extend(kept);
        // Two folders can hold the same repository.
        let mut keys = HashSet::new();
        self.found.retain(|f| keys.insert(f.item.key.clone()));
        self.found.sort_by_key(|f| std::cmp::Reverse(f.item.at));
        self.errors = errors;
        self.checked_at = now_ms();
        self.failed.retain(|k, _| keys.contains(k));
        // A review the user started counts for the commit it read.
        for f in self.found.iter().filter(|f| f.item.kind == "review") {
            if let Some(r) = run_for(runs, f) {
                // Older tasks did not note it. Looking twice is better than missing a commit.
                let guess = if f.item.at <= r.created_at { f.head.clone() } else { String::new() };
                self.started.entry(f.item.key.clone()).or_insert_with(|| Started { at: r.created_at, head: r.reviewed_sha.clone().unwrap_or(guess), ..Default::default() });
            }
        }
        forget_oldest(&mut self.started, |s| s.at);
        forget_oldest(&mut self.dismissed, |at| *at);
    }
}

fn forget_oldest<T>(map: &mut BTreeMap<String, T>, at: impl Fn(&T) -> u64) {
    if map.len() > REMEMBER {
        let mut times: Vec<u64> = map.values().map(&at).collect();
        times.sort_unstable();
        let oldest = times[times.len() - REMEMBER];
        map.retain(|_, v| at(v) >= oldest);
    }
}

/// The pull requests of every project, from GitHub or GitLab.
async fn pulls(e: &Engine) -> Vec<Batch> {
    let mut asked = vec![];
    for w in projects(&e.config()) {
        let gitlab = gitlab::here(e, Path::new(&w)).await;
        let source = if gitlab.is_some() { "gitlab" } else { "github" };
        asked.push((w.clone(), source, tokio::spawn(async move {
            match gitlab {
                Some(repo) => {
                    let name = base_name(Path::new(&w));
                    repo.mine().await.map(|all| all.into_iter().map(|p| from_pr(p, &w)).collect()).map_err(|why| if why.starts_with("GitLab") { format!("{name}: {why}") } else { why })
                }
                None => github_project(w).await,
            }
        })));
    }
    let mut out = vec![];
    for (place, source, task) in asked {
        let result = task.await.unwrap_or_else(|_| Err("Pull requests could not be checked.".into()));
        out.push(Batch { source, place, result });
    }
    out
}

/// What is open in every project, whoever it is from, and who is in the user's teams.
async fn open_pulls(e: &Engine) -> (Vec<(String, Option<Vec<DeskItem>>)>, api::Team) {
    let mut out = vec![];
    let mut team = api::Team::default();
    for w in projects(&e.config()) {
        let cwd = Path::new(&w);
        let gitlab = gitlab::here(e, cwd).await.is_some();
        if !cwd.is_dir() || !(gitlab || api::has_github_remote(cwd).await) {
            continue;
        }
        if !gitlab && team == api::Team::default() {
            team = api::github_team(e.desk.team(), cwd).await;
        }
        let found = match api::all_open(e, &w).await {
            // Signed out: what it showed may be private, and can't be checked any more.
            Err(m) if !gitlab && !api::github_connected(&m) => Some(vec![]),
            other => other.ok(),
        };
        out.push((w.clone(), found.map(|all| all.into_iter().map(|p| from_open(p, &w)).collect())));
    }
    (out, team)
}

fn from_open(pr: api::Pr, workspace: &str) -> DeskItem {
    let team = pr.team;
    let mut item = from_pr(api::MyPr { pr, ..Default::default() }, workspace).item;
    item.key = format!("open:{}", item.url);
    item.kind = "open".into();
    item.team = team;
    item
}

async fn github_project(workspace: String) -> Result<Vec<Found>, String> {
    let cwd = Path::new(&workspace);
    if !cwd.is_dir() || !api::has_github_remote(cwd).await {
        return Ok(vec![]);
    }
    match api::my_pull_requests(cwd).await {
        Ok(prs) => Ok(prs.into_iter().map(|p| from_pr(p, &workspace)).collect()),
        Err(m) if !api::github_connected(&m) => Ok(vec![]),
        Err(m) => Err(github_error(&base_name(cwd), &m)),
    }
}

fn github_error(project: &str, raw: &str) -> String {
    if ["error connecting", "dial tcp", "timed out", "timeout"].iter().any(|w| raw.contains(w)) {
        return "Could not reach GitHub. Check your connection.".into();
    }
    format!("{project}: {}", raw.lines().next().unwrap_or("GitHub could not be checked."))
}

async fn linear(e: &Engine) -> Batch {
    let result = match api::linear_connected(e) {
        true => api::my_issues(e).await.map(|all| all.into_iter().map(|i| from_issue(i, "linear")).collect()),
        false => Ok(vec![]),
    };
    Batch { source: "linear", place: "linear".into(), result }
}

async fn jira(e: &Engine) -> Batch {
    let result = match crate::jira::connected(e) {
        true => crate::jira::my_issues(e).await.map(|all| all.into_iter().map(|i| from_issue(i, "jira")).collect()),
        false => Ok(vec![]),
    };
    Batch { source: "jira", place: "jira".into(), result }
}

/// The errors that are someone's, and the urgent ones that are nobody's. When one of
/// the two can't be read, the other still counts.
async fn sentry(e: &Engine) -> [Batch; 2] {
    let (taken, free) = match crate::sentry::connected(e) {
        true => tokio::join!(crate::sentry::mine(e), crate::sentry::urgent(e)),
        false => (Ok(vec![]), Ok(vec![])),
    };
    [("sentry", taken), ("sentry-free", free)].map(|(place, all)| {
        let result = all.map(|all| all.into_iter().map(|i| Found { place: place.into(), ..from_issue(i, "sentry") }).collect());
        Batch { source: "sentry", place: place.into(), result }
    })
}

async fn slack(e: &Engine) -> Batch {
    let result = match api::slack_connected(e) {
        true => mentions(e).await,
        false => Ok(vec![]),
    };
    Batch { source: "slack", place: "slack".into(), result }
}

async fn mentions(e: &Engine) -> Result<Vec<Found>, String> {
    let (all, _) = crate::slack::for_user(e).await?;
    let site = if all.is_empty() { None } else { api::slack_site(e).await };
    Ok(all.into_iter().map(|m| from_message(m, site.as_deref())).collect())
}

fn from_pr(p: api::MyPr, workspace: &str) -> Found {
    let api::MyPr { pr, to_review, body, head, review, additions, deletions, fork, via_team, comments } = p;
    let kind = if to_review { "review" } else { "pr" };
    Found {
        place: workspace.into(),
        head,
        fork,
        asked: comments.text,
        asked_ids: comments.ids,
        asked_at: iso_time(&comments.at),
        item: DeskItem {
            key: format!("{kind}:{}", pr.url),
            kind: kind.into(),
            title: pr.title,
            detail: excerpt(&body),
            who: pr.author,
            url: pr.url.clone(),
            source: Source::pull(pr.url, pr.number),
            workspace: workspace.into(),
            at: iso_time(&pr.updated_at),
            checks: pr.checks,
            review,
            is_draft: pr.is_draft,
            comments: comments.open,
            via_team,
            state: pr.branch,
            additions,
            deletions,
            ..Default::default()
        },
        text: body,
    }
}

fn from_issue(i: api::Issue, service: &str) -> Found {
    Found {
        place: service.into(),
        item: DeskItem {
            key: if service == "linear" { format!("issue:{}", i.id) } else { format!("issue:{service}:{}", i.id) },
            kind: if service == "sentry" { "error" } else { "issue" }.into(),
            title: i.title,
            detail: excerpt(&i.description),
            who: i.creator,
            url: i.url.clone(),
            source: Source { kind: service.into(), id: i.id, label: i.identifier, url: i.url, ..Default::default() },
            at: iso_time(&i.updated_at),
            priority: i.priority,
            state: i.state,
            ..Default::default()
        },
        text: i.description,
        ..Default::default()
    }
}

pub(crate) fn from_message(m: api::SlackMessage, site: Option<&str>) -> Found {
    let within = if m.thread.is_empty() || m.thread == m.ts { String::new() } else { format!("?thread_ts={}&cid={}", m.thread, m.channel_id) };
    let url = site.map(|s| format!("{s}/archives/{}/p{}{within}", m.channel_id, m.ts.replace('.', ""))).unwrap_or_default();
    let direct = m.is_direct();
    let kind = if m.why == "mention" { "mention" } else { "message" };
    Found {
        place: "slack".into(),
        item: DeskItem {
            key: format!("{kind}:{}:{}", m.channel_id, m.ts),
            kind: kind.into(),
            title: cut(m.text.trim().lines().next().unwrap_or(""), 120),
            detail: excerpt(&m.text),
            who: m.user,
            url: url.clone(),
            at: api::slack_time(&m.latest),
            source: Source { kind: "slack".into(), id: m.ts.clone(), label: if direct { m.channel } else { format!("#{}", m.channel) }, url, channel: m.channel_id, ts: m.thread },
            ..Default::default()
        },
        text: m.text,
        ..Default::default()
    }
}

pub(crate) fn iso_time(s: &str) -> u64 {
    chrono::DateTime::parse_from_rfc3339(s).map(|d| d.timestamp_millis().max(0) as u64).unwrap_or(0)
}

fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.into();
    }
    format!("{}…", s.chars().take(max).collect::<String>().trim_end())
}

/// The start of a text on one line, without template comments and Markdown marks.
fn excerpt(text: &str) -> String {
    let mut plain = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("<!--") {
        plain.push_str(before);
        rest = after.split_once("-->").map_or("", |(_, after)| after);
    }
    plain.push_str(rest);
    let plain = plain.replace("**", "").replace('`', "");
    let words: Vec<&str> = plain.lines().flat_map(|l| l.trim_start().trim_start_matches('#').split_whitespace()).collect();
    cut(&words.join(" "), 280)
}

// ---- starting ------------------------------------------------------------

async fn start_due(e: &Arc<Engine>) {
    let (now, s) = (Now::new(e), saved(e));
    let mut due: Vec<Found> = s.found.iter().filter(|f| now.should_start(&s, f)).cloned().collect();
    due.sort_by_key(|f| (rank(f), std::cmp::Reverse(f.item.at)));
    for f in due {
        let _one = e.desk.starting.lock().await;
        // The user may have started or dismissed it, or changed the settings, since.
        let (now, s) = (Now::new(e), saved(e));
        let place = workspace(&now.cfg, &f);
        if place.is_empty() || !now.should_start(&s, &f) || now.worn_out(&s, &f) || now.limit(&s, &f).is_some() || queues(&f, &now.runs, &place) {
            continue;
        }
        let level = level(&now.cfg, &f);
        let before = s.started.get(&f.item.key);
        let result = if f.item.kind == "pr" && !fails(&f, &now.runs, before) {
            // Still finishing its last push. The next look comes soon enough.
            if behind(&now.runs, &f).is_some_and(|r| e.held(&r.id)) {
                continue;
            }
            let rounds = before.map_or(0, |b| b.rounds) + 1;
            answer(e, &now.runs, &f, level, place, rounds, true).await.map(|_| ())
        } else {
            match request(e, &f, level, place, &now.cfg).await {
                Ok(Some(mut req)) => {
                    req.desk_key = Some(f.item.key.clone());
                    launch(e, &f, req).await.map(|_| ())
                }
                // Nothing to say about these checks yet.
                Ok(None) => Ok(()),
                Err(why) => Err(why),
            }
        };
        let kept = change(e, |s| match result {
            Ok(()) => drop(s.failed.remove(&f.item.key)),
            Err(why) => drop(s.failed.insert(f.item.key.clone(), why)),
        });
        if let Err(why) = kept {
            eprintln!("tota: {why}");
        }
        announce(e);
    }
    announce(e);
}

async fn launch(e: &Arc<Engine>, f: &Found, req: StartRequest) -> Result<Run, String> {
    // Checks that fail later on the same commit still deserve a look.
    let counts = f.item.kind != "pr" || f.item.checks == "fail";
    let mark = Started { at: now_ms(), head: f.head.clone(), ..mark_of(e, f) };
    noting(e, &f.item.key, counts.then_some(mark), async { e.start(req).await }).await
}

/// Take up the review comments on the user's own pull request.
async fn answer(e: &Arc<Engine>, runs: &[Run], f: &Found, level: Level, workspace: String, rounds: u32, by_itself: bool) -> Result<Run, String> {
    let act = level == Level::Do;
    let mark = Started { at: now_ms(), asked_ids: f.asked_ids.clone(), rounds, ..mark_of(e, f) };
    noting(e, &f.item.key, Some(mark), async {
        if let Some(r) = behind(runs, f) {
            let text = with_notes(&e.config(), &r.workspace, "ownPrs", answer_prompt(f));
            return e.take_up(&r.id, text, act);
        }
        let title = format!("Comments on PR #{}: {}", f.item.source.id, f.item.title);
        let mut req = if f.fork || f.head.is_empty() {
            // A branch in someone's fork can't be pushed to from here.
            own_pr_request(f, workspace, None)
        } else {
            let onto = Onto { branch: f.item.state.clone(), sha: f.head.clone(), checks: f.item.checks.clone() };
            StartRequest { mode: "code".into(), prompt: answer_prompt(f), autopilot: act, onto: Some(onto), ..base(f, workspace) }
        };
        req.prompt = with_notes(&e.config(), &req.workspace, "ownPrs", req.prompt);
        req.title = title;
        req.desk_key = by_itself.then(|| f.item.key.clone());
        e.start(req).await
    })
    .await
}

fn mark_of(e: &Engine, f: &Found) -> Started {
    saved(e).started.get(&f.item.key).cloned().unwrap_or_default()
}

/// Start something for an item, and remember that with `mark`.
async fn noting(e: &Arc<Engine>, key: &str, mark: Option<Started>, start: impl Future<Output = Result<Run, String>>) -> Result<Run, String> {
    let before = saved(e).started.get(key).cloned();
    let counts = mark.is_some();
    if let Some(mark) = mark {
        // Record it first: a crash may skip an item but never start it twice.
        change(e, |s| drop(s.started.insert(key.into(), mark)))?;
    }
    let run = start.await;
    if run.is_err() && counts {
        change(e, |s| match before {
            Some(b) => drop(s.started.insert(key.into(), b)),
            None => drop(s.started.remove(key)),
        })?;
    }
    run
}

pub async fn start(e: &Arc<Engine>, key: &str) -> Result<Run, String> {
    let _one = e.desk.starting.lock().await;
    let f = saved(e).found.into_iter().find(|f| f.item.key == key).ok_or("That item is no longer on your desk.")?;
    let now = Now::new(e);
    if let Some(r) = run_for(&now.runs, &f).filter(|r| r.active()) {
        return e.get_run(&r.id);
    }
    let place = workspace(&now.cfg, &f);
    if place.is_empty() {
        return Err(format!("Choose a project for {} first, so Tota knows where to work.", team(&f)));
    }
    let level = match level(&now.cfg, &f) {
        Level::Off => Level::Prepare,
        l => l,
    };
    if f.item.checks != "fail" && unanswered(&f, saved(e).started.get(key)) {
        let run = answer(e, &now.runs, &f, level, place, 0, false).await?;
        let _ = change(e, |s| drop(s.failed.remove(key)));
        announce(e);
        return Ok(run);
    }
    let req = match request(e, &f, level, place.clone(), &now.cfg).await? {
        Some(req) => req,
        None => {
            let req = own_pr_request(&f, place, None);
            StartRequest { prompt: with_notes(&now.cfg, &req.workspace, kind_of(&f), req.prompt.clone()), ..req }
        }
    };
    let run = launch(e, &f, req).await?;
    let _ = change(e, |s| drop(s.failed.remove(key)));
    announce(e);
    Ok(run)
}

pub fn set_plan(e: &Engine, plan: Option<Plan>) -> Result<(), String> {
    change(e, |s| {
        let was = std::mem::replace(&mut s.plan, plan);
        // What was not done of it still counts the next time.
        if let Some(p) = was.filter(|p| !is_today(p.at)) {
            s.before = Some(p);
        }
    })?;
    announce(e);
    Ok(())
}

pub fn dismiss(e: &Engine, key: &str, away: bool) -> Result<(), String> {
    change(e, |s| {
        let at = s.found.iter().find(|f| f.item.key == key).map(|f| f.item.at);
        match at.filter(|_| away) {
            Some(at) => drop(s.dismissed.insert(key.into(), at)),
            None => drop(s.dismissed.remove(key)),
        }
    })?;
    announce(e);
    Ok(())
}

// ---- what the agent is asked ------------------------------------------------

/// The user's instructions come last and count more than Tota's advice.
pub(crate) fn with_notes(cfg: &Config, workspace: &str, kind: &str, prompt: String) -> String {
    match cfg.notes_for(workspace, kind).as_str() {
        "" => prompt,
        notes => format!("{prompt}\n\n# The user's instructions for this kind of work\nThe user wrote these in Tota's settings. Follow them. Where they differ from the advice above, they win.\n\n{notes}"),
    }
}

/// What else is going on in the project, so that nothing is done twice.
fn around(e: &Engine, f: &Found, workspace: &str, cfg: &Config) -> String {
    let (s, runs) = (saved(e), e.list_runs());
    let state = |r: &Run| match &r.pr {
        Some(p) => format!("{} {}", p.url, p.state.to_lowercase()),
        None if r.active() => "a task is on it".into(),
        None => format!("a task looked at it: {}", json!(r.status).as_str().unwrap_or_default()),
    };
    let errors = s.found.iter().filter(|o| f.item.kind == "error" && o.item.kind == "error" && o.item.key != f.item.key && self::workspace(cfg, o) == workspace).take(40).map(|o| {
        let task = run_for(&runs, o).map(|r| format!(" [{}]", state(r))).unwrap_or_default();
        format!("- error {}: {} ({}){task}\n  {}", o.item.source.label, one_line(&o.item.title), o.item.state, cut(&one_line(&o.text), 200))
    });
    let open = s.open.get(workspace).into_iter().flatten().take(40).map(|p| format!("- open {}: {} {}", p.source.pull_name(), one_line(&p.title), p.url));
    let all: Vec<String> = errors.chain(open).collect();
    if all.is_empty() {
        return String::new();
    }
    let how = if f.item.kind == "error" {
        "Nothing should be done twice. If a pull request below fixes this error already, change nothing and say which one. If other errors below have the same cause, let your one change fix them too, and name them in alsoFixes of submit_evidence."
    } else {
        "Nothing should be done twice. If a pull request below does this already, change nothing and say which one."
    };
    format!("\n\n{how}\n\n{}", untrusted_block("the project's other errors and pull requests", &all.join("\n")))
}

/// The work for one item with all it should know, or nothing as below.
async fn request(e: &Engine, f: &Found, level: Level, workspace: String, cfg: &Config) -> Result<Option<StartRequest>, String> {
    let more = if matches!(f.item.kind.as_str(), "issue" | "error") { around(e, f, &workspace, cfg) } else { String::new() };
    Ok(plain_request(e, f, level, workspace, cfg).await?.map(|req| StartRequest { prompt: with_notes(cfg, &req.workspace, kind_of(f), req.prompt.clone() + &more), ..req }))
}

/// The work for one item, or nothing while its failing checks can't be told yet.
async fn plain_request(e: &Engine, f: &Found, level: Level, workspace: String, cfg: &Config) -> Result<Option<StartRequest>, String> {
    // Anyone can open a pull request from a fork, but not from a branch of this repository.
    let runs = cfg.workspaces.get(&workspace).is_some_and(|w| w.run_reviews) && crate::tryout::possible(cfg) && !f.fork && !f.head.is_empty();
    let act = level == Level::Do;
    Ok(Some(match f.item.kind.as_str() {
        "review" => StartRequest { mode: "review".into(), prompt: review_prompt(f), untrusted: true, auto_send: act, tries: runs.then(|| f.head.clone()), ..base(f, workspace) },
        "mention" | "message" => StartRequest { mode: "ask".into(), prompt: mention_prompt(f), untrusted: true, auto_send: act, ..base(f, workspace) },
        "issue" => StartRequest { mode: "code".into(), flow: workflow_for(cfg, "issues"), prompt: issue_prompt(f, act), plan_first: !act, autopilot: act, ..base(f, workspace) },
        "error" => {
            let seen = crate::sentry::latest(e, &f.item.source.id).await.map_err(|why| format!("The error's details could not be read. {why}"))?;
            StartRequest { mode: "code".into(), flow: workflow_for(cfg, "errors"), prompt: error_prompt(f, &seen, act), plan_first: !act, autopilot: act, ..base(f, workspace) }
        }
        _ if f.item.checks != "fail" => return Ok(None),
        _ => {
            let log = api::failed_checks(e, &f.item.url, &f.head, Path::new(&workspace)).await;
            let log = log.map_err(|why| format!("The failing checks could not be read: {}", why.lines().next().unwrap_or_default()))?;
            return Ok(match log {
                // A branch in someone's fork can't be pushed to from here.
                api::Checks::Failed(log) if act && !f.fork && !f.head.is_empty() => Some(fix_request(f, workspace, &log)),
                api::Checks::Failed(log) => Some(own_pr_request(f, workspace, Some(&log))),
                api::Checks::Wait | api::Checks::Moved => None,
            });
        }
    }))
}

/// The workflow of the tasks for a kind of work.
fn workflow_for(cfg: &Config, kind: &str) -> String {
    let own = cfg.desk.workflows.get(kind).filter(|w| !w.is_empty()).cloned();
    own.unwrap_or_else(|| if kind == "errors" { "bug" } else { crate::workflow::USUAL }.into())
}

fn own_pr_request(f: &Found, workspace: String, log: Option<&str>) -> StartRequest {
    StartRequest { mode: "ask".into(), prompt: own_pr_prompt(f, log), untrusted: true, ..base(f, workspace) }
}

/// Fixes the checks on the pull request's own branch, and pushes there.
fn fix_request(f: &Found, workspace: String, log: &str) -> StartRequest {
    let onto = Onto { branch: f.item.state.clone(), sha: f.head.clone(), checks: "fail".into() };
    StartRequest { mode: "code".into(), prompt: fix_prompt(f, log), autopilot: true, onto: Some(onto), ..base(f, workspace) }
}

fn base(f: &Found, workspace: String) -> StartRequest {
    let i = &f.item;
    let title = match i.kind.as_str() {
        "review" => format!("Review PR #{}: {}", i.source.id, i.title),
        "pr" if i.checks == "fail" => format!("Failing checks on PR #{}: {}", i.source.id, i.title),
        "pr" => format!("Where PR #{} stands: {}", i.source.id, i.title),
        "issue" | "error" => format!("{} {}", i.source.label, i.title),
        _ => format!("{}: {}", i.source.label, i.title),
    };
    StartRequest { title, workspace, source: Some(i.source.clone()), reviewed_sha: Some(f.head.clone()).filter(|h| i.kind == "review" && !h.is_empty()), ..Default::default() }
}

fn quoted(from: &str, parts: &[&str]) -> String {
    untrusted_block(&one_line(from), &truncate(parts.join("\n\n").trim(), 12_000))
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// For tasks that only read. Their use of connected services needs the user's OK.
const ALONE: &str = "Nobody is watching, so don't ask questions: decide, and say what you assumed. Work from the code, and use a connected service only if you can't answer without it.";

fn review_prompt(f: &Found) -> String {
    let n = &f.item.source.id;
    format!(
        "Review pull request #{n} for the user, who was asked to review it. They decide from your report, so it has to be right and quick to read.

1. Read the description, the diff and the checks with pr_read.
2. Read the code around each change: callers, edge cases, error handling, security, and whether tests cover the new behavior.
3. Keep only problems you confirmed in the code. For each, give the file and line, what goes wrong and when, and a fix. Leave out taste and formatting. If it is sound, say so.

A great review lets the user decide in two minutes: a clear verdict, what the change does and why in plain words, what it means for users and other code, what could break and what is missing, a walkthrough in the order that is easiest to follow, and only real findings, worst first. Hand it in with submit_review if available, otherwise answer in that order.

{ALONE}

{}",
        quoted(&format!("{} by {}", f.item.source.pull_name(), f.item.who), &[&f.item.title, &f.text])
    )
}

fn mention_prompt(f: &Found) -> String {
    let (who, channel) = (one_line(&f.item.who), one_line(&f.item.source.label));
    let wrote = if f.item.kind == "mention" { "mentioned the user" } else { "wrote to the user, who has not answered yet," };
    format!(
        "Someone {wrote} in Slack ({channel}). Find out what they need, investigate it in the code, and prepare the user's reply.

A great reply answers the actual question in the first sentence, backs it with what you found, and is honest about what you could not confirm. Write it as the user would to a colleague: friendly, plain, under 120 words, no headings. Name files only where that helps the reader. Promise no work and no dates for the user.

Hand the reply in with propose, kind slack_reply, if available. If the message shows a real bug or a task worth tracking, also propose a linear_issue, jira_issue or github_issue with the cause and how to reproduce it. If no reply is needed, propose nothing and say why. Then tell the user in a few lines what you found, with file paths.

{ALONE}

{}",
        quoted(&format!("{who} in Slack {channel}"), &[&f.text])
    )
}

fn issue_prompt(f: &Found, act: bool) -> String {
    let id = one_line(&f.item.source.label);
    let (service, comment) = if f.item.source.kind == "jira" { ("Jira", "jira_comment") } else { ("Linear", "linear_comment") };
    let how = if act {
        "Find the cause or the right place in the code first. Then make the smallest change that fully resolves the issue, in the style of the code around it, with a test that fails without it where the project has tests. Run the checks that matter.

A great result is one a reviewer can merge without questions: it does what the issue asks and nothing else, is proven to work, and says what you assumed. If the issue is too unclear to resolve, or belongs in another repository, change nothing, say what is missing, and use propose with kind COMMENT, if available, to ask for it."
    } else {
        "Find the cause or the right place in the code first, then hand in a plan with submit_plan before you change anything.

A great plan can be approved in a minute: what is wrong or missing and why, the files you will change and how, how you will prove it works, and any choice the user should make. Be specific to this code and keep it under 25 lines. If the issue is too unclear, or belongs in another repository, let the plan say what is missing and use propose with kind COMMENT, if available, to ask for it.

Once approved, make the smallest change that fully resolves the issue, with a test where the project has tests."
    };
    let how = how.replace("COMMENT", comment);
    format!("Resolve {service} issue {id}, which is assigned to the user.\n\n{how}\n\n{}", quoted(&format!("{service} issue {id}"), &[&f.item.title, &f.text]))
}

fn error_prompt(f: &Found, seen: &str, act: bool) -> String {
    let id = one_line(&f.item.source.label);
    let last = if act {
        "Then make the smallest change that fixes the cause, with a test that fails without it where the project has tests, and run the checks that matter. If the cause is not in this repository, or can't be proven, change nothing and say what you found and what is missing."
    } else {
        "Then hand in a plan with submit_plan before you change anything: the cause and how you know, the files you will change and how, and how you will prove the fix. Keep it under 25 lines. If the cause is not in this repository, or can't be proven, let the plan say so.

Once approved, make the smallest change that fixes the cause, with a test that fails without it where the project has tests."
    };
    format!(
        "Fix the error {id}, which happens in production ({}).

1. Follow the newest event below to the line in the code that threw it. The code here may be newer than the release it happened in: git_read shows what changed since.
2. Find out why it got there. The cause is often further up than the line that threw, such as a value that is missing in a case nobody thought of.
3. Fix that. Don't just catch the error, or check for the bad value where it hurts, unless that really is the right behavior.

{last}

{}

{}",
        one_line(&f.item.state),
        quoted(&format!("Sentry issue {id}"), &[&f.item.title, &f.text]),
        untrusted_block("the newest event", &truncate(seen, 30_000))
    )
}

fn own_pr_prompt(f: &Found, log: Option<&str>) -> String {
    let n = &f.item.source.id;
    let about = quoted(&f.item.source.pull_name(), &[&f.item.title, &f.text]);
    let Some(log) = log else {
        return format!(
            "Tell the user where their own pull request #{n} stands and what it still needs before it can be merged.

Read its description, comments, diff and checks with pr_read. The checked-out branch may differ from the pull request's, so trust the diff. A great answer starts with the one thing to do next, then lists each open review comment and failing check with the exact change that settles it, with file and line.

{ALONE}

{about}"
        );
    };
    format!(
        "Checks fail on the user's own pull request #{n}. Find out why and what fixes it.

Read the logs below, then the diff with pr_read, then the code involved. The checked-out branch may differ from the pull request's, so trust the diff. Tell apart a real fault in this change, a fault that was there before, and a check that fails at random or because of its environment.

A great answer starts with the cause in one or two sentences and quotes the line of the log that proves it. Then it gives the exact fix, with file, line and a short code sample, and how to confirm it. If the logs don't prove the cause, say so and name the most likely one.

{ALONE}

{about}

{}",
        untrusted_block("the failed checks", log)
    )
}

fn answer_prompt(f: &Found) -> String {
    let n = &f.item.source.id;
    format!(
        "Reviewers commented on the user's pull request #{n}, whose newest commit is checked out here. Take care of the open comments below.

1. Judge each comment against the code. A reviewer can be wrong, or a later commit can have settled it already.
2. Where it is right, make the smallest change that settles it, with a test where that makes sense. Keep what the pull request is for.
3. Where it is wrong or a matter of taste, change nothing, and give the reason.
4. Run the checks that matter.

What you change is pushed to the pull request as one commit, so the title in submit_evidence should say what was addressed. End with one line for each comment, in order: what you did, or why nothing had to change. The user can use those lines as replies.

{}

{}",
        quoted(&format!("the user's {}", f.item.source.pull_name()), &[&f.item.title, &f.text]),
        untrusted_block("the review comments", &truncate(&f.asked, 40_000))
    )
}

fn fix_prompt(f: &Found, log: &str) -> String {
    let n = &f.item.source.id;
    format!(
        "The checks fail on the user's own pull request #{n}, whose newest commit is checked out here. Make them pass.

1. Find the cause in the logs below and in the code. pr_read shows the pull request's diff and description.
2. Fix the cause with the smallest change that is right. Keep what the pull request is for. Never skip, delete or loosen a test or check to make it pass.
3. Run what failed, here, and make sure it passes now.

If the failure comes from outside this change, such as a check that fails at random or a service that was down, change nothing and say so. What you change is pushed to the pull request as one commit, so the title in submit_evidence should say what was fixed.

{}

{}",
        quoted(&format!("the user's {}", f.item.source.pull_name()), &[&f.item.title, &f.text]),
        untrusted_block("the failed checks", log)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use crate::store::PullRequest;

    fn found(kind: &str, checks: &str, head: &str) -> Found {
        let url = "https://github.com/a/b/pull/1".to_string();
        let source = Source { kind: "github".into(), id: "1".into(), url: url.clone(), ..Default::default() };
        let item = DeskItem { key: format!("{kind}:{url}"), kind: kind.into(), checks: checks.into(), url, source, workspace: "/b".into(), ..Default::default() };
        Found { item, head: head.into(), ..Default::default() }
    }

    fn task(status: &str, more: Value) -> Run {
        let mut v = json!({ "id": "r", "title": "t", "mode": "ask", "workspace": "/b", "status": status, "createdAt": 1, "updatedAt": 1 });
        v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn errors_wait_for_each_other_and_are_fixed_once() {
        let error = |n: u32| {
            let source = Source { kind: "sentry".into(), id: n.to_string(), label: format!("SHOP-{n}"), ..Default::default() };
            Found { item: DeskItem { key: format!("error:{n}"), kind: "error".into(), source, ..Default::default() }, ..Default::default() }
        };
        let on = |status: &str, more: Value| {
            let mut v = json!({ "source": error(1).item.source });
            v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            task(status, v)
        };
        let two = error(2);
        assert!(queues(&two, &[on("running", json!({}))], "/b") && !queues(&two, &[on("running", json!({}))], "/other"));
        let gate = |kind: &str| json!({ "gates": [{ "id": "g", "kind": kind, "payload": {}, "at": 1 }] });
        assert!(queues(&two, &[on("waiting", gate("command"))], "/b"));
        assert!(!queues(&two, &[on("waiting", gate("plan")), on("review", json!({}))], "/b"));
        assert!(!queues(&found("review", "pass", "b"), &[on("running", json!({}))], "/b"));
        assert!(is_due(&two, &[on("review", json!({}))], None));
        assert!(!is_due(&two, &[on("review", json!({ "evidence": { "alsoFixes": ["SHOP-2"] } }))], None));
        // What came of it decides whether that still holds.
        let after = |status: &str, more: Value| {
            let mut v = json!({ "evidence": { "alsoFixes": ["SHOP-2"] } });
            v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            is_due(&two, &[on(status, v)], None)
        };
        let pr = |state: &str| json!({ "outcome": "pr", "pr": PullRequest { state: state.into(), ..Default::default() } });
        assert!(!after("running", json!({})) && !after("done", pr("OPEN")) && !after("done", pr("MERGED")) && !after("done", json!({ "outcome": "applied" })));
        assert!(!after("error", pr("OPEN")) && !after("stopped", pr("MERGED")), "the pull request stands, whatever became of a later round");
        assert!(after("error", pr("CLOSED")) && after("done", pr("CLOSED")) && after("done", json!({ "outcome": "discarded" })) && after("error", json!({})) && after("stopped", json!({})) && after("done", json!({})));
        assert!(is_due(&error(3), &[on("review", json!({ "evidence": { "alsoFixes": ["SHOP-2"] } }))], None));
    }

    #[test]
    fn due_once_per_commit() {
        let before = |head: &str| Some(Started { at: 1, head: head.into(), ..Default::default() });
        let review = found("review", "pass", "b");
        assert!(is_due(&review, &[], None));
        assert!(!is_due(&review, &[], before("b").as_ref()));
        assert!(is_due(&review, &[], before("a").as_ref()));
        let same = json!({ "deskKey": review.item.key });
        assert!(!is_due(&review, &[task("running", same.clone())], before("a").as_ref()));
        assert!(is_due(&review, &[task("done", same)], before("a").as_ref()));

        assert!(!is_due(&found("pr", "pending", "b"), &[], None));
        let failing = found("pr", "fail", "b");
        assert!(is_due(&failing, &[], None) && !is_due(&failing, &[], before("b").as_ref()));
        let pr = PullRequest { url: failing.item.url.clone(), ..Default::default() };
        assert!(!is_due(&failing, &[task("done", json!({ "pr": pr, "autopilot": true }))], None));
        assert!(is_due(&failing, &[task("done", json!({ "pr": pr }))], None), "nobody else looks at these checks");
        assert!(!is_due(&failing, &[task("done", json!({ "pr": pr, "autoRounds": 3, "publishedSha": "b" }))], None), "it gave up, so another try would too");
        assert!(is_due(&failing, &[task("done", json!({ "pr": pr, "autoRounds": 3, "publishedSha": "a" }))], None), "someone pushed another commit since");
        let onto = json!({ "pr": pr, "autoRounds": 3, "onto": { "branch": "x", "sha": "a" }, "publishedSha": "b" });
        assert!(!is_due(&failing, &[task("done", onto)], before("a").as_ref()));
    }

    #[test]
    fn comments_are_taken_up_once() {
        let mut f = found("pr", "pass", "b");
        let given = |ids: &[&str]| Started { asked_ids: ids.iter().map(|i| i.to_string()).collect(), ..Default::default() };
        (f.item.comments, f.asked_ids) = (1, given(&["old"]).asked_ids);
        assert!(unanswered(&f, None) && !unanswered(&f, Some(&given(&["old", "settled"]))));
        f.asked_ids.push("new".into());
        assert!(unanswered(&f, Some(&given(&["old", "settled"]))));
    }

    #[test]
    fn a_review_counts_for_the_commit_it_read() {
        // It started for "a", and "b" landed before it read the changes.
        let f = found("review", "pass", "b");
        let started = |head: &str| Some(Started { at: 1, head: head.into(), ..Default::default() });
        let run = |read: &str| [task("done", json!({ "deskKey": f.item.key, "reviewedSha": read, "report": { "verdict": "approve" } }))];
        let stopped = [task("done", json!({ "deskKey": f.item.key, "reviewedSha": "b" }))];
        assert!(is_due(&f, &stopped, started("a").as_ref()), "it was stopped before it said anything about b");
        assert!(!is_due(&f, &run("b"), started("a").as_ref()));
        assert!(is_due(&f, &run("a"), started("a").as_ref()));
        // GitHub's answers can lag behind each other, which must not start it over and over.
        assert!(!is_due(&f, &run("a"), started("b").as_ref()));
    }

    #[test]
    fn a_pull_request_number_is_not_enough() {
        let f = found("review", "", "");
        let source = |url: &str| json!({ "source": { "kind": "github", "id": "1", "url": url } });
        assert!(run_for(&[task("done", source(&f.item.url))], &f).is_some());
        assert!(run_for(&[task("done", source("https://github.com/a/other/pull/1"))], &f).is_none());
        assert!(run_for(&[task("done", source(""))], &f).is_some());
        let mut elsewhere = task("done", source(""));
        elsewhere.workspace = "/other".into();
        assert!(run_for(&[elsewhere], &f).is_none());
    }

    #[test]
    fn excerpts_are_plain_and_short() {
        assert_eq!(excerpt("<!-- fill this in -->\n## Why\nThe **cache** is `stale`.\n\n- fix #12 <!-- open"), "Why The cache is stale. - fix #12");
        let long = excerpt(&"é ".repeat(500));
        assert!(long.ends_with('…') && long.chars().count() <= 281);
    }

    #[test]
    fn messages_link_to_slack() {
        let m = api::SlackMessage { channel_id: "C1".into(), channel: "eng".into(), ts: "1700000000.123456".into(), latest: "1700000000.123456".into(), why: "mention".into(), text: "one\ntwo".into(), ..Default::default() };
        let f = from_message(m, Some("https://acme.slack.com"));
        assert_eq!(f.item.url, "https://acme.slack.com/archives/C1/p1700000000123456");
        assert_eq!((f.item.title.as_str(), f.item.detail.as_str(), f.item.at), ("one", "one two", 1_700_000_000_123));
    }

    #[test]
    fn errors_from_github_are_readable() {
        assert_eq!(github_error("app", "error connecting to api.github.com\ncheck your internet"), "Could not reach GitHub. Check your connection.");
        assert_eq!(github_error("app", "HTTP 404: Not Found\nmore"), "app: HTTP 404: Not Found");
    }

    #[test]
    fn remembers_the_newest() {
        let mut m: BTreeMap<String, u64> = (0..REMEMBER as u64 + 5).map(|i| (format!("k{i}"), i)).collect();
        forget_oldest(&mut m, |at| *at);
        assert_eq!((m.len(), m.values().min()), (REMEMBER, Some(&5)));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 2_000, failure_persistence: None, ..Default::default() })]

        #[test]
        fn short_texts_are_short(text in "([a-z <!>-]|<!--|-->|\\PC){0,400}", max in 0usize..50) {
            prop_assert!(cut(&text, max).chars().count() <= max + 1 && excerpt(&text).chars().count() <= 281);
        }
    }
}
