//! Everything Tota keeps under `~/.tota`: config, secrets, one file per run,
//! and an append-only log of decisions and outward actions.

use crate::util::{home_dir, now_ms, write_atomic};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub version: u32,
    /// Counts the saves, so that the window can't overwrite a change it has not seen.
    pub rev: u64,
    /// system | light | dark. Empty: not chosen since this is kept here.
    pub theme: String,
    pub active_workspace: String,
    pub recent_workspaces: Vec<String>,
    pub workspaces: BTreeMap<String, WorkspaceConfig>,
    pub memory: Vec<MemoryRule>,
    pub slack_channels: String,
    pub linear_team: String,
    /// The Jira projects to read and, if it is one, to create issues in. Empty: all of them.
    pub jira_project: String,
    pub github_draft_default: bool,
    pub daily_cap_usd: f64,
    pub max_steps_per_run: u32,
    pub max_concurrent: usize,
    pub max_routine_runs_per_day: u32,
    pub plan_gate_sensitive: bool,
    pub sensitive_paths: Vec<String>,
    pub sandbox: bool,
    /// Plan my day also starts work on what is in the plan.
    pub plan_starts: bool,
    pub notifications: bool,
    /// Show the icon in the menu bar, and keep working when the window closes.
    pub menu_bar: bool,
    /// A shortcut that opens a box for a new task from any app.
    pub quick_keys: bool,
    /// Find out how a project runs as soon as it is added.
    pub set_up_projects: bool,
    /// What does the work: `claude-code`, or else pi, which has its own settings.
    pub agent: String,
    /// For Claude Code. Empty: its own choice.
    pub claude_model: String,
    pub claude_effort: String,
    /// Workflows the user made or changed. See `workflow`.
    pub workflows: Vec<crate::workflow::Workflow>,
    /// What Tota does by itself with the user's work.
    pub desk: DeskConfig,
    /// Inbox items the user put away, and when. Newer activity brings them back.
    pub inbox_dismissed: BTreeMap<String, u64>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            version: 2,
            rev: 0,
            theme: String::new(),
            active_workspace: String::new(),
            recent_workspaces: vec![],
            workspaces: BTreeMap::new(),
            memory: vec![],
            slack_channels: String::new(),
            linear_team: String::new(),
            jira_project: String::new(),
            github_draft_default: true,
            daily_cap_usd: 25.0,
            max_steps_per_run: 80,
            max_concurrent: 3,
            max_routine_runs_per_day: 20,
            plan_gate_sensitive: true,
            sensitive_paths: ["**/auth/**", "**/migrations/**", ".github/workflows/**", ".env*"]
                .map(String::from)
                .to_vec(),
            sandbox: true,
            plan_starts: false,
            notifications: true,
            menu_bar: true,
            quick_keys: true,
            set_up_projects: true,
            agent: String::new(),
            claude_model: String::new(),
            claude_effort: String::new(),
            workflows: vec![],
            desk: DeskConfig::default(),
            inbox_dismissed: BTreeMap::new(),
        }
    }
}

/// How far Tota goes by itself with one kind of work.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[default]
    Off,
    /// Get it ready, and let the user take the last step.
    Prepare,
    /// Take the last step too.
    Do,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DeskConfig {
    /// The user has looked at these settings and turned them on. Nothing starts before.
    pub on: bool,
    /// Pull requests waiting for the user's review.
    pub reviews: Level,
    /// Issues assigned to the user.
    pub issues: Level,
    /// Errors in Sentry.
    pub errors: Level,
    /// Slack messages that mention the user.
    pub mentions: Level,
    /// The user's own pull requests with failing checks.
    pub own_prs: Level,
    /// Tasks started by itself per day.
    pub per_day: u32,
    /// Which project a Linear team (such as `ENG`), a Jira project (`jira:ENG`), a Sentry project (`sentry:shop`), a Slack channel (`#eng`) or
    /// every other Slack message (`slack`) belongs to.
    pub projects: BTreeMap<String, String>,
    /// What the user wants done for each kind of work, by the names of the levels (`reviews`, `errors`).
    pub notes: BTreeMap<String, String>,
    /// The workflow of the tasks for issues and errors, by those names. Unset: the project's for issues, Bug fix for errors.
    pub workflows: BTreeMap<String, String>,
    /// The user's own Slack member id.
    pub slack_user: String,
    /// List direct messages too, and new replies in threads the user wrote in. They never start a task by themselves.
    pub slack_direct: bool,
    pub slack_threads: bool,
}

impl Default for DeskConfig {
    fn default() -> Self {
        DeskConfig {
            on: false,
            reviews: Level::Prepare,
            issues: Level::Prepare,
            errors: Level::Prepare,
            mentions: Level::Prepare,
            own_prs: Level::Prepare,
            per_day: 12,
            projects: BTreeMap::new(),
            notes: BTreeMap::new(),
            workflows: BTreeMap::new(),
            slack_user: String::new(),
            slack_direct: true,
            slack_threads: true,
        }
    }
}

/// Something ready to leave Tota: a reply, an issue, a comment. Only the user,
/// or a setting they chose, sends it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Proposal {
    pub id: String,
    /// slack_reply | linear_issue | linear_comment | jira_issue | jira_comment | gitlab_issue | sentry_comment | github_issue | pr_review
    pub kind: String,
    /// Where it goes, in words: `#eng`, `ENG-103`, `PR #12`.
    pub target: String,
    /// Issues only.
    pub title: String,
    pub body: String,
    /// ready | sent | dismissed
    pub state: String,
    /// The result, once sent.
    pub url: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Finding {
    /// critical | warning | nit
    pub severity: String,
    pub title: String,
    pub file: String,
    pub line: Option<u32>,
    pub detail: String,
    pub fix: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WalkStep {
    pub title: String,
    pub text: String,
    pub files: Vec<String>,
}

/// Something short a review says about the change, with its place in the code if there is one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Point {
    pub text: String,
    pub file: String,
    pub line: Option<u32>,
}

/// Something said about a pull request before this review, and what became of it. See `again`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Earlier {
    pub id: String,
    /// finding | comment
    pub kind: String,
    pub severity: String,
    pub title: String,
    pub file: String,
    pub line: Option<u32>,
    pub detail: String,
    pub fix: String,
    /// Who wrote the comment, and where it is.
    pub by: String,
    pub url: String,
    /// open | fixed | gone. Empty: nobody has looked yet.
    pub state: String,
    pub proof: String,
    /// The commit in which a finding is at that line. Empty: not known.
    pub sha: String,
}

/// What a review has to go through.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Before {
    pub items: Vec<Earlier>,
    /// The agent has this list.
    pub told: bool,
    /// What is missing from the list, and why.
    pub miss: String,
    /// The newest commit when the list was made. Empty: not known.
    pub sha: String,
}

/// What a review found, in a form the app can lay out.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Report {
    /// approve | comment | changes
    pub verdict: String,
    pub summary: String,
    /// The change explained in reading order.
    pub walkthrough: Vec<WalkStep>,
    pub findings: Vec<Finding>,
    /// What was run to try the change, and what came of it. Empty: nothing.
    pub tried: String,
    /// What changes for users and other code, what could break for them, and what is missing. An empty list means there
    /// is nothing. Unset on reports from older versions.
    pub impact: Option<Vec<Point>>,
    pub breaking: Option<Vec<Point>>,
    pub gaps: Option<Vec<Point>>,
    /// Earlier findings and open review comments, the open ones first.
    pub earlier: Vec<Earlier>,
    /// What this review could not go through.
    pub missed: String,
    /// When it was handed in, and the commit it is about. Unset on reports from older versions.
    pub at: u64,
    pub sha: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WorkspaceConfig {
    /// Shell command run in each new worktree, e.g. `bun install`.
    pub setup_command: String,
    /// Merge Autopilot's pull requests once their checks pass.
    pub auto_merge: bool,
    /// Look after the pull requests Tota opens here until they are merged.
    pub look_after: bool,
    /// What Tota does by itself here. Unset: as everywhere.
    pub levels: Option<Levels>,
    /// With its own levels: what to do here besides what the general settings say, for each kind of work.
    pub notes: BTreeMap<String, String>,
    /// The same for the workflows of its issues and errors.
    pub workflows: BTreeMap<String, String>,
    /// `provider/model` for new tasks. Empty: pi's own choice.
    pub model: String,
    /// What a new Code task may do, as the task box calls it. Empty: edit.
    pub access: String,
    /// The workflow of a new Code task. Empty: Feature. `none`: none.
    pub workflow: String,
    /// Reviews of pull requests from this repository run their code. See `tryout`.
    pub run_reviews: bool,
    /// It was just added, and waits to be set up.
    pub set_up_due: bool,
}

/// The branch of someone's pull request, and the commit to start from.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Onto {
    pub branch: String,
    pub sha: String,
    /// How its checks were when the task started.
    pub checks: String,
}

/// How far to go with each kind of work.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Levels {
    pub reviews: Level,
    pub issues: Level,
    /// None in settings from before there were errors: as everywhere.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<Level>,
    pub mentions: Level,
    pub own_prs: Level,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Channels {
    /// Chosen in the general settings. Empty: some of those the bot is in.
    pub only: Vec<String>,
    /// Those that belong to a project. They are read too, if they exist.
    pub also: Vec<String>,
}

impl Config {
    /// The project a Linear issue (by its label, such as `ENG-103`) or a Slack
    /// message (by its channel, such as `#eng`) belongs to, or nothing. Empty
    /// when its project was removed, so that it is not quietly given to another.
    pub fn project_for(&self, kind: &str, label: &str) -> Option<&String> {
        let at = |key: &str| self.desk.projects.get(key);
        match kind {
            "slack" => at(&label.to_lowercase()).or_else(|| at("slack")),
            "linear" => at(label.split('-').next().unwrap_or_default()),
            "sentry" => at(&format!("sentry:{}", label.rsplit_once('-').map_or(label, |(p, _)| p).to_lowercase())),
            "jira" => at(&format!("jira:{}", label.split('-').next().unwrap_or_default())),
            _ => None,
        }
    }

    pub fn levels_for(&self, workspace: &str) -> Levels {
        let d = &self.desk;
        let general = Levels { reviews: d.reviews, issues: d.issues, errors: Some(d.errors), mentions: d.mentions, own_prs: d.own_prs };
        let own = self.workspaces.get(workspace).and_then(|w| w.levels).unwrap_or(general);
        Levels { errors: own.errors.or(general.errors), ..own }
    }

    /// The user's instructions for one kind of work, the general ones first.
    pub fn notes_for(&self, workspace: &str, kind: &str) -> String {
        let own = self.workspaces.get(workspace).filter(|w| w.levels.is_some()).and_then(|w| w.notes.get(kind));
        [self.desk.notes.get(kind), own].into_iter().flatten().map(|n| n.trim()).filter(|n| !n.is_empty()).collect::<Vec<_>>().join("\n\n")
    }

    /// The workflow of the tasks for a kind of work.
    pub fn workflow_for(&self, workspace: &str, kind: &str) -> String {
        let own = self.workspaces.get(workspace).filter(|w| w.levels.is_some()).and_then(|w| w.workflows.get(kind));
        let chosen = [own, self.desk.workflows.get(kind)].into_iter().flatten().find(|w| !w.is_empty());
        chosen.cloned().unwrap_or_else(|| if kind == "errors" { "bug" } else { crate::workflow::USUAL }.into())
    }

    /// The Linear team new issues go to: the project's own if it has just one.
    pub fn team_for(&self, workspace: &str) -> String {
        only_one(self.teams_of(|p| p == workspace)).unwrap_or_else(|| self.linear_team.trim().to_uppercase())
    }

    /// The same for Jira projects.
    pub fn jira_project_for(&self, workspace: &str) -> String {
        only_one(self.jira_of(|p| p == workspace)).or_else(|| only_one(keys(&self.jira_project))).unwrap_or_default()
    }

    fn teams_of(&self, whose: impl Fn(&str) -> bool) -> Vec<String> {
        self.desk.projects.iter().filter(|(k, p)| *k != "slack" && !k.starts_with(['#']) && !k.contains(':') && whose(p)).map(|(k, _)| k.clone()).collect()
    }

    fn jira_of(&self, whose: impl Fn(&str) -> bool) -> Vec<String> {
        self.desk.projects.iter().filter(|(_, p)| whose(p)).filter_map(|(k, _)| k.strip_prefix("jira:")).map(String::from).collect()
    }

    /// The Linear teams to read. None means all of them, and a project's own
    /// are added to a choice.
    pub fn teams(&self) -> Vec<String> {
        let general = Some(self.linear_team.trim().to_uppercase()).filter(|t| !t.is_empty());
        chosen(general.into_iter().collect(), self.teams_of(|p| !p.is_empty()))
    }

    /// The same for Jira projects.
    pub fn jira_projects(&self) -> Vec<String> {
        chosen(keys(&self.jira_project), self.jira_tied())
    }

    /// The Sentry projects to look at, or nothing if the user has not said which are theirs. Empty: all of them.
    pub fn sentry_projects(&self) -> Option<Vec<String>> {
        let own: Vec<String> = self.desk.projects.iter().filter(|(_, p)| !p.is_empty()).filter_map(|(k, _)| k.strip_prefix("sentry:")).map(String::from).collect();
        (!own.is_empty() || self.recent_workspaces.len() == 1).then_some(own)
    }

    /// Jira projects that belong to one of the user's projects.
    pub fn jira_tied(&self) -> Vec<String> {
        self.jira_of(|p| !p.is_empty())
    }

    /// The Slack channels to read.
    pub fn channels(&self) -> Channels {
        let own = self.desk.projects.iter().filter(|(_, p)| !p.is_empty()).filter_map(|(k, _)| k.strip_prefix('#'));
        Channels { only: crate::integrations::parse_channels(&self.slack_channels), also: own.map(String::from).collect() }
    }
}

fn only_one(mut all: Vec<String>) -> Option<String> {
    all.pop().filter(|_| all.is_empty())
}

/// `eng, shop` as `ENG` and `SHOP`.
fn keys(list: &str) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for k in list.split([',', ' ']).filter(|k| !k.is_empty()).map(str::to_uppercase) {
        if !all.contains(&k) {
            all.push(k);
        }
    }
    all
}

fn chosen(general: Vec<String>, own: Vec<String>) -> Vec<String> {
    if general.is_empty() {
        return vec![];
    }
    let mut all = [general, own].concat();
    all.sort();
    all.dedup();
    all
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryRule {
    pub id: String,
    pub rule: String,
    /// Workspace path, or empty for every workspace.
    #[serde(default)]
    pub workspace: String,
    #[serde(default)]
    pub created_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Trigger {
    /// slack | linear | jira | sentry | github (pull requests, GitLab's too) | schedule
    pub kind: String,
    /// For Slack, which messages: `mentions` of the user, `direct` messages to them, or empty for those in `channel`.
    pub messages: String,
    pub channel: String,
    /// For a Slack channel: messages from apps count too, such as alerts.
    pub bots: bool,
    pub keyword: String,
    pub label: String,
    pub every_minutes: u32,
    pub daily_at: String,
    /// For a schedule: the days it runs, 1 for Monday to 7 for Sunday. None: every day.
    pub days: Vec<u8>,
}

/// One time a routine started a task, or tried to.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Firing {
    pub at: u64,
    pub title: String,
    /// The task, if one was started.
    pub run_id: Option<String>,
    /// How that task ended, kept when the user deletes it.
    pub ended: Option<Status>,
    /// Why none was started.
    pub error: Option<String>,
    /// How often in a row that happened.
    pub times: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Routine {
    pub id: String,
    pub title: String,
    pub enabled: bool,
    pub workspace: String,
    pub trigger: Trigger,
    pub instruction: String,
    pub mode: String,
    /// For Code: open and look after the pull request without asking.
    pub autopilot: bool,
    /// For Code: a workflow. Empty: none.
    pub workflow: String,
    /// For Ask: what it picks from the user's day starts without asking.
    pub starts_work: bool,
    pub created_at: u64,
    pub last_fired_at: Option<u64>,
    pub last_checked_at: Option<u64>,
    pub last_error: Option<String>,
    /// What it started and what went wrong, oldest first.
    pub history: Vec<Firing>,
    /// Events already handled. `None` until the first check, which records
    /// what exists so that history does not start a flood of runs.
    pub seen: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Secrets {
    pub slack_token: String,
    pub linear_api_key: String,
    pub jira: JiraLogin,
    pub gitlab: GitlabLogin,
    pub sentry: SentryLogin,
    /// A private calendar link (ICS), which works like a password.
    pub calendar_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct JiraLogin {
    /// acme.atlassian.net
    pub site: String,
    pub email: String,
    pub token: String,
    /// Set when the token only works through Atlassian's shared address.
    pub cloud_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GitlabLogin {
    /// gitlab.com, or a server of one's own, with its port if it has one.
    pub host: String,
    pub token: String,
    pub user: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SentryLogin {
    /// Where the organization's data lives, such as us.sentry.io.
    pub host: String,
    pub org: String,
    pub token: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Queued,
    Running,
    /// Paused on a question or approval.
    Waiting,
    /// Finished with changes that need a decision.
    Review,
    Done,
    Stopped,
    Error,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Message {
    pub id: String,
    /// user | assistant | tool | error | info | change
    pub role: String,
    pub text: String,
    /// Files in the task's folder for pictures, which the user sent along.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<String>,
    pub at: u64,
    /// The thread it came from, when the user did not write it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<ThreadRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// Tools: `None` while running, then whether it succeeded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ok: Option<bool>,
    /// What the agent changed about Tota itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<Change>,
    /// A step of the task's workflow that began or ended here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<crate::flow::Step>,
    /// Said or done by the one that checks the change, not by the one that made it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub reviewer: bool,
}

/// A review comment the agent was given.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Ask {
    /// What the agent calls it.
    pub n: String,
    pub thread: String,
    /// The last thing said in it.
    pub last: String,
    /// About the whole change, which can be answered but not resolved.
    pub whole: bool,
    /// What to say. Empty: nothing, because nothing was asked.
    pub reply: Option<String>,
}

/// What the last look at a pull request came to, so that the user sees why something happens or doesn't.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Watch {
    pub at: u64,
    pub text: String,
    /// It can't go on by itself, or not now.
    pub trouble: bool,
}

/// Something the agent changed about Tota, for the user to see and take back.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Change {
    /// settings | routine | rule | project | task | connection
    pub area: String,
    /// add | edit | remove, or what was done with a project or tasks. Empty for settings.
    pub op: String,
    /// The name of the routine, project or connection.
    pub title: String,
    pub rows: Vec<ChangeRow>,
    /// The rule, or the instructions of a routine or of new tasks.
    pub text: String,
    /// The rule before.
    pub was: String,
    pub undone: bool,
    /// It can't be taken back.
    pub fixed: bool,
    pub edit: Edit,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChangeRow {
    /// The project, when it is only for that.
    pub at: String,
    pub name: String,
    pub from: String,
    pub to: String,
}

/// What was there and what came instead.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Edit {
    /// Where in the settings, as a JSON pointer.
    Settings(Vec<(String, serde_json::Value, serde_json::Value)>),
    Routine { before: Option<Box<Routine>>, after: Option<Box<Routine>> },
    Rule { before: Option<MemoryRule>, after: Option<MemoryRule> },
    Project { before: Option<Listed>, after: Option<Listed> },
    Archive { ids: Vec<String>, on: bool },
    /// A queue, by the ids of its tasks.
    Order { before: Vec<String>, after: Vec<String> },
    Connection { before: Option<crate::mcp::Server>, after: Option<crate::mcp::Server> },
    /// Something that can't be taken back.
    Act { op: String, ids: Vec<String> },
}

/// A project on the list, and what goes with it when it is taken off.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Listed {
    pub path: String,
    pub at: usize,
    /// It was the open one.
    pub active: bool,
    /// The teams, projects and channels that belong to it.
    pub keys: Vec<String>,
    /// Those that were on.
    pub routines: Vec<String>,
}

impl Default for Edit {
    fn default() -> Self {
        Edit::Settings(vec![])
    }
}

/// Another task, as it was called when it said something.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ThreadRef {
    pub id: String,
    pub title: String,
    pub workspace: String,
}

/// Where a run came from, so results can be sent back there.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Source {
    /// linear | jira | sentry | slack | github | gitlab
    pub kind: String,
    pub id: String,
    pub label: String,
    pub url: String,
    pub channel: String,
    pub ts: String,
}

impl Source {
    /// A pull request, wherever it lives.
    pub fn pull(url: String, number: u64) -> Self {
        let (kind, label) = if crate::gitlab::is_mr(&url) { ("gitlab", format!("MR !{number}")) } else { ("github", format!("PR #{number}")) };
        Source { kind: kind.into(), id: number.to_string(), label, url, ..Default::default() }
    }

    pub fn is_pull(&self) -> bool {
        matches!(self.kind.as_str(), "github" | "gitlab")
    }

    /// For the agent: `GitHub pull request #4`.
    pub fn pull_name(&self) -> String {
        if self.kind == "gitlab" { format!("GitLab merge request !{}", self.id) } else { format!("GitHub pull request #{}", self.id) }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Gate {
    pub id: String,
    pub kind: String,
    pub payload: Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PullRequest {
    pub url: String,
    pub number: u64,
    pub state: String,
    pub is_draft: bool,
    /// pass | fail | pending | none
    pub checks: String,
    pub review: String,
    /// It can't be merged, because `base` changed the same lines.
    pub conflicts: bool,
    /// The branch it goes to.
    pub base: String,
    pub checked_at: u64,
    /// 0 while it isn't, and for those merged before this was noted.
    pub merged_at: u64,
}

/// The newest commits of the branch a pull request goes to, brought into the task's copy.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Join {
    /// The commit that came in. What is published next has it as its second parent.
    pub sha: String,
    /// The files right after that, conflicts and all.
    pub tree: String,
    /// The files with conflicts.
    pub files: Vec<String>,
}

/// A part of the work that a research ended with. See `research`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Part {
    pub id: String,
    pub title: String,
    /// What to do, for an agent that knows nothing else.
    pub text: String,
    pub done_when: Vec<String>,
    /// feature | bug | quick
    pub flow: String,
    /// The earlier parts it builds on, by their ids.
    pub needs: Vec<String>,
    /// The task that was made from it. The user may have deleted that since.
    pub run: Option<String>,
}

/// Which part of its parent's work a task does, and which others have to be done before.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PartOf {
    pub id: String,
    pub needs: Vec<String>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub title: String,
    pub mode: String,
    pub workspace: String,
    pub status: Status,
    pub created_at: u64,
    pub updated_at: u64,
    #[serde(default)]
    pub base_sha: Option<String>,
    /// The user's last commit when the task started; the parent of what it publishes.
    #[serde(default)]
    pub head_sha: Option<String>,
    #[serde(default)]
    pub base_branch: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub worktree: Option<String>,
    #[serde(default)]
    pub session_file: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    /// Whether it may change files. Unset on tasks from older versions.
    #[serde(default)]
    pub allow_edits: Option<bool>,
    /// Works without approvals, then opens and looks after the pull request.
    #[serde(default)]
    pub autopilot: bool,
    /// The user does not want to be asked about what stays inside its copy.
    #[serde(default)]
    pub no_ask: bool,
    /// What the user allowed for the whole task, by the kinds the extension gave.
    #[serde(default)]
    pub allowed: Vec<String>,
    /// The pull request the user just agreed to, until it is opened.
    #[serde(default, skip_serializing)]
    pub pr_ok: Option<Value>,
    /// The changes to Tota the user just approved, as they were shown.
    #[serde(default, skip_serializing)]
    pub change_ok: Vec<Value>,
    /// Attempts to fix failing checks since the user's last message, and the
    /// commit the last one was for.
    #[serde(default)]
    pub auto_rounds: u32,
    #[serde(default)]
    pub auto_sha: Option<String>,
    /// The pull request's commit when its review started.
    #[serde(default)]
    pub reviewed_sha: Option<String>,
    /// It was given logs or comments along the way, which others wrote. Older tasks did not note it, so they count as if.
    #[serde(default = "yes")]
    pub heard_others: bool,
    /// It works on a pull request the user opened, and pushes there.
    #[serde(default)]
    pub onto: Option<Onto>,
    /// This review runs the pull request's code, at this commit. See `tryout`.
    #[serde(default)]
    pub tries: Option<String>,
    /// What tools made in its copy was deleted to free space. Going on with the task makes it again. See `warm`.
    #[serde(default)]
    pub cold: bool,
    /// The folders with installed packages its copy began with, and so gets again. Others only the agent can bring back.
    #[serde(default)]
    pub packages: Vec<String>,
    /// The desk item this task was started for by itself.
    #[serde(default)]
    pub desk_key: Option<String>,
    /// Send what it proposes without asking, because the user chose that.
    #[serde(default)]
    pub auto_send: bool,
    #[serde(default)]
    pub proposals: Vec<Proposal>,
    #[serde(default)]
    pub report: Option<Report>,
    #[serde(default)]
    pub before: Before,
    #[serde(default)]
    pub plan_first: bool,
    #[serde(default)]
    pub include_uncommitted: bool,
    /// Started from an outside message, so commands need approval.
    #[serde(default)]
    pub untrusted: bool,
    /// It counts as that because it read the user's day.
    #[serde(default)]
    pub read_day: bool,
    /// How much work it handed out from there.
    #[serde(default)]
    pub day_started: usize,
    #[serde(default)]
    pub routine_id: Option<String>,
    #[serde(default)]
    pub source: Option<Source>,
    #[serde(default)]
    pub evidence: Option<Value>,
    #[serde(default)]
    pub pr: Option<PullRequest>,
    /// applied | discarded | pr
    #[serde(default)]
    pub outcome: Option<String>,
    /// Tree last applied or pushed. Work beyond it needs a new decision.
    #[serde(default)]
    pub settled_tree: Option<String>,
    /// The tree last applied to the user's files, and the commit last pushed.
    #[serde(default)]
    pub applied_tree: Option<String>,
    #[serde(default)]
    pub published_sha: Option<String>,
    /// The user has seen that this task failed.
    #[serde(default)]
    pub seen: bool,
    /// Finds out how the project runs. Works alone in a copy that nothing is kept of. See `howto`.
    #[serde(default)]
    pub sets_up: bool,
    /// Autopilot met something only the user can settle, and waits for them. What they chose stays chosen:
    /// it goes on with their next message.
    #[serde(default)]
    pub auto_held: bool,
    /// Tota looks after its pull request: failing checks and review comments. See `care`.
    #[serde(default)]
    pub care: bool,
    /// It works on that right now, so what it changes is pushed.
    #[serde(default)]
    pub caring: bool,
    #[serde(default)]
    pub care_rounds: u32,
    /// How often its answers could not be posted. They wait in `asked`.
    #[serde(default)]
    pub care_tries: u32,
    /// How often in a row the task failed on it, and when it is tried again.
    #[serde(default)]
    pub care_fails: u32,
    #[serde(default)]
    pub care_after: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watch: Option<Watch>,
    /// The last word of each talk it has taken up, and links to what it said itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub care_seen: Vec<String>,
    /// The review comments of this round.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asked: Vec<Ask>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub join: Option<Join>,
    /// The task it was started from. That one may be gone by now.
    #[serde(default)]
    pub parent: Option<String>,
    /// A question that ends with a design and a split into parts. It never changes files. See `research`.
    #[serde(default)]
    pub research: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Part>,
    /// The part it was made from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<PartOf>,
    /// How many tasks are above it, also when those are deleted.
    #[serde(default)]
    pub depth: u8,
    /// The tasks that asked for this one's result and still wait for it.
    #[serde(default)]
    pub report_to: Vec<String>,
    /// How often it started or messaged others since the user last wrote.
    #[serde(default)]
    pub relays: u32,
    /// Its place in the project's queue, lowest first, until its turn. See `line`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u64>,
    /// What the first one in the queue waits for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub line_why: String,
    /// When it started from the queue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_at: Option<u64>,
    /// The steps it goes through before its pull request. See `flow`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow: Option<crate::flow::Flow>,
    /// The user put this task out of sight. It comes back when it goes on.
    #[serde(default)]
    pub archived: bool,
    /// Messages the agent has not been given yet.
    #[serde(default)]
    pub unsent: Vec<String>,
    #[serde(default)]
    pub unsent_pictures: Vec<String>,
    #[serde(default)]
    pub cost_usd: f64,
    #[serde(default)]
    pub steps: u32,
    #[serde(default)]
    pub files_changed: usize,
    #[serde(default)]
    pub additions: u64,
    #[serde(default)]
    pub deletions: u64,
    #[serde(default)]
    pub gates: Vec<Gate>,
    #[serde(default)]
    pub messages: Vec<Message>,
}

impl Run {
    /// Whether Autopilot is on and not waiting for the user.
    pub fn on_autopilot(&self) -> bool {
        self.autopilot && !self.auto_held
    }

    /// Tota looks after its pull request, on Autopilot or because the user asked for that.
    pub fn follows(&self) -> bool {
        (self.autopilot || self.care) && !self.auto_held
    }

    /// What it has changed goes out by itself.
    pub fn lands(&self) -> bool {
        self.on_autopilot() || (self.caring && self.follows())
    }

    /// Works in its own copy of the project and may change it.
    pub fn edits(&self) -> bool {
        self.allow_edits.unwrap_or(self.mode == "code" || self.worktree.is_some())
    }

    /// Waits in the queue, and has not started.
    pub fn lined(&self) -> bool {
        self.line.is_some() && self.status == Status::Queued
    }

    pub fn active(&self) -> bool {
        matches!(self.status, Status::Queued | Status::Running | Status::Waiting)
    }

    /// List entry: the run without its transcript.
    pub fn summary(&mut self) -> Run {
        let (messages, before) = (std::mem::take(&mut self.messages), std::mem::take(&mut self.before));
        let copy = self.clone();
        (self.messages, self.before) = (messages, before);
        copy
    }

    pub fn push(&mut self, role: &str, text: impl Into<String>) -> Message {
        let m = Message {
            id: format!("m{}-{}", now_ms(), self.messages.len()),
            role: role.into(),
            text: text.into(),
            at: now_ms(),
            ..Default::default()
        };
        self.messages.push(m.clone());
        m
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntry {
    pub at: u64,
    pub action: String,
    pub detail: String,
    #[serde(default)]
    pub run_id: Option<String>,
    /// What the user wrote with an answer. `detail` ends with it too.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub feedback: String,
}

pub struct Paths {
    pub home: PathBuf,
}

impl Paths {
    pub fn default_home() -> PathBuf {
        std::env::var_os("TOTA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join(".tota"))
    }
    pub fn config(&self) -> PathBuf {
        self.home.join("state.json")
    }
    pub fn routines(&self) -> PathBuf {
        self.home.join("routines.json")
    }
    pub fn desk(&self) -> PathBuf {
        self.home.join("desk.json")
    }
    pub fn howto(&self) -> PathBuf {
        self.home.join("howto.json")
    }
    pub fn shared(&self) -> PathBuf {
        self.home.join("shared.json")
    }
    pub fn secrets(&self) -> PathBuf {
        self.home.join("secrets.json")
    }
    pub fn audit(&self) -> PathBuf {
        self.home.join("audit.jsonl")
    }
    pub fn runs(&self) -> PathBuf {
        self.home.join("runs")
    }
    pub fn run(&self, id: &str) -> PathBuf {
        self.runs().join(format!("{id}.json"))
    }
    pub fn shots(&self, id: &str) -> PathBuf {
        self.home.join("shots").join(id)
    }
    pub fn worktrees(&self) -> PathBuf {
        self.home.join("worktrees")
    }
    pub fn worker(&self) -> PathBuf {
        self.home.join("worker")
    }
}

pub fn save<T: Serialize>(path: &Path, value: &T, private: bool) -> Result<(), String> {
    let json = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    write_atomic(path, &json, private)
}

/// Read a JSON file. A damaged file is set aside, never silently overwritten.
pub fn load<T: for<'a> Deserialize<'a>>(path: &Path) -> Option<T> {
    let raw = std::fs::read_to_string(path).ok()?;
    match serde_json::from_str(&raw) {
        Ok(v) => Some(v),
        Err(e) => {
            eprintln!("tota: {} is unreadable ({e}); keeping a copy", path.display());
            let _ = std::fs::rename(path, path.with_extension(format!("broken-{}", now_ms())));
            None
        }
    }
}

pub fn load_runs(paths: &Paths) -> Vec<Run> {
    let Ok(dir) = std::fs::read_dir(paths.runs()) else {
        return vec![];
    };
    dir.flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| load::<Run>(&p))
        .collect()
}

pub fn read_audit(paths: &Paths, limit: usize) -> Vec<AuditEntry> {
    let raw = std::fs::read_to_string(paths.audit()).unwrap_or_default();
    raw.lines()
        .rev()
        .take(limit)
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Entries from `from` up to `to`, oldest first. The log only grows, so this
/// finds the place by halving instead of reading all of it.
pub fn read_audit_between(paths: &Paths, from: u64, to: u64) -> Vec<AuditEntry> {
    audit_between(&paths.audit(), from, to).unwrap_or_default()
}

/// The computer's clock can be set back a little, which puts entries out of order.
const CLOCK_SLACK: u64 = 60 * 60_000;

fn audit_between(path: &Path, from: u64, to: u64) -> std::io::Result<Vec<AuditEntry>> {
    use std::io::{BufRead, BufReader, Seek, SeekFrom};
    let parse = |line: &[u8]| serde_json::from_slice::<AuditEntry>(line).ok();
    let mut f = BufReader::new(std::fs::File::open(path)?);
    let mut line = vec![];
    // Everything that ends before `low` is older. The first entry after `high` is not.
    let (mut low, mut high) = (0, f.get_ref().metadata()?.len());
    while high - low > 64 * 1024 {
        let middle = low + (high - low) / 2;
        f.seek(SeekFrom::Start(middle))?;
        f.read_until(b'\n', &mut vec![])?;
        let next = loop {
            line.clear();
            if f.read_until(b'\n', &mut line)? == 0 {
                break None;
            }
            if let Some(entry) = parse(&line) {
                break Some(entry.at);
            }
        };
        if next.is_some_and(|at| at < from.saturating_sub(CLOCK_SLACK)) {
            low = middle;
        } else {
            high = middle;
        }
    }
    f.seek(SeekFrom::Start(low))?;
    if low > 0 {
        f.read_until(b'\n', &mut vec![])?;
    }
    let mut out = vec![];
    loop {
        line.clear();
        if f.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        let Some(entry) = parse(&line) else { continue };
        if entry.at >= to.saturating_add(CLOCK_SLACK) {
            break;
        }
        if (from..to).contains(&entry.at) {
            out.push(entry);
        }
    }
    out.sort_by_key(|a| a.at);
    Ok(out)
}

/// Version 1 kept everything, tokens and transcripts included, in one
/// world-readable `state.json`. Split it up and keep the original privately.
/// Until every part is saved the original stays in `state.v1.pending`, and the
/// next launch tries again.
pub fn migrate_v1(paths: &Paths) {
    let pending = paths.home.join("state.v1.pending");
    let is_v1 = |raw: &String| serde_json::from_str::<Value>(raw).is_ok_and(|v| v.is_object() && v.get("version").is_none());
    let current = std::fs::read_to_string(paths.config()).ok().filter(is_v1);
    if let Some(raw) = &current
        && let Err(e) = write_atomic(&pending, raw, true)
    {
        eprintln!("tota: could not start the upgrade: {e}");
        return;
    }
    let Ok(raw) = std::fs::read_to_string(&pending) else { return };
    match split_v1(paths, &raw, current.is_some()) {
        Ok(()) => {
            let _ = std::fs::rename(&pending, paths.home.join("state.v1.json"));
        }
        Err(e) => eprintln!("tota: the upgrade is incomplete and will be retried: {e}"),
    }
}

fn split_v1(paths: &Paths, raw: &str, replace_config: bool) -> Result<(), String> {
    let old: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    // On a retry, leave what was already saved (and perhaps edited since).
    fn save_new<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
        if path.exists() { Ok(()) } else { save(path, value, true) }
    }
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();

    let secrets = Secrets {
        slack_token: Some(s(&old, "slackWebhook"))
            .filter(|t| t.starts_with("xox"))
            .unwrap_or_default(),
        linear_api_key: s(&old, "linearApiKey"),
        ..Default::default()
    };
    if !secrets.slack_token.is_empty() || !secrets.linear_api_key.is_empty() {
        save_new(&paths.secrets(), &secrets)?;
    }

    for r in old["runs"].as_array().into_iter().flatten() {
        let id = s(r, "id");
        if id.is_empty() || !valid_id(&id) {
            continue;
        }
        let at = r["createdAt"].as_u64().unwrap_or(0);
        let mut messages: Vec<Message> = vec![];
        for (i, m) in r["messages"].as_array().into_iter().flatten().enumerate() {
            let role = match m["role"].as_str().unwrap_or("") {
                "me" => "user",
                "tota" => "assistant",
                "tool" => "tool",
                "error" => "error",
                _ => "info",
            };
            let text = s(m, "text");
            if messages.last().is_some_and(|l| l.role == "error" && l.text == text) {
                continue; // v1 recorded errors twice
            }
            messages.push(Message {
                id: format!("v1-{i}"),
                role: role.into(),
                text,
                at,
                tool: m["toolName"].as_str().map(String::from),
                ok: (role == "tool").then_some(true),
                ..Default::default()
            });
        }
        let run = serde_json::json!({
            "id": id, "title": s(r, "title"), "mode": s(r, "mode"), "workspace": s(r, "workspace"),
            "status": if r["status"] == "error" { "error" } else { "stopped" },
            "createdAt": at, "updatedAt": at, "messages": messages,
        });
        save_new(&paths.run(&id), &run)?;
    }

    let mut cfg = Config {
        active_workspace: s(&old, "activeWorkspace"),
        linear_team: s(&old, "linearTeam"),
        ..Config::default()
    };
    cfg.recent_workspaces = serde_json::from_value(old["recentWorkspaces"].clone()).unwrap_or_default();
    if let Some(cap) = old["dailyCapUsd"].as_f64() {
        cfg.daily_cap_usd = cap;
    }
    if let Some(b) = old["planGateSensitive"].as_bool() {
        cfg.plan_gate_sensitive = b;
    }
    if let Some(b) = old["githubDraftDefault"].as_bool() {
        cfg.github_draft_default = b;
    }
    for m in old["memory"].as_array().into_iter().flatten() {
        cfg.memory.push(MemoryRule {
            id: s(m, "id"),
            rule: s(m, "rule"),
            workspace: String::new(),
            created_at: m["createdAt"].as_u64().unwrap_or(0),
        });
    }
    let routines: Vec<Routine> = old["routines"]
        .as_array()
        .into_iter()
        .flatten()
        // The two built-in samples never ran; the new form offers templates.
        .filter(|r| !matches!(r["id"].as_str(), Some("r-slack" | "r-pr")))
        .map(|r| Routine {
            id: s(r, "id"),
            title: s(r, "title"),
            instruction: s(r, "instruction"),
            workspace: cfg.active_workspace.clone(),
            mode: "ask".into(),
            created_at: now_ms(),
            trigger: Trigger {
                kind: match s(r, "triggerSource").as_str() {
                    "Slack" => "slack",
                    "Linear" => "linear",
                    "GitHub" => "github",
                    _ => "schedule",
                }
                .into(),
                daily_at: "09:00".into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .collect();
    save_new(&paths.routines(), &routines)?;
    if replace_config {
        save(&paths.config(), &cfg, true)?;
    }
    Ok(())
}

/// Ids become file names, so keep them boring.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() < 80
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn a_project_with_its_own_automation_can_have_its_own_workflows() {
        let mut c = Config::default();
        assert_eq!((c.workflow_for("/p", "issues"), c.workflow_for("/p", "errors")), ("usual".into(), "bug".into()));
        c.desk.workflows.insert("issues".into(), "mine".into());
        let own = WorkspaceConfig { workflows: [("issues".to_string(), "project:careful".to_string()), ("errors".into(), String::new())].into(), ..Default::default() };
        c.workspaces.insert("/p".into(), own.clone());
        assert_eq!(c.workflow_for("/p", "issues"), "mine", "it goes by the general settings");
        c.workspaces.insert("/p".into(), WorkspaceConfig { levels: Some(Levels::default()), ..own });
        assert_eq!((c.workflow_for("/p", "issues"), c.workflow_for("/p", "errors"), c.workflow_for("/q", "issues")), ("project:careful".into(), "bug".into(), "mine".into()));
    }

    #[test]
    fn a_jira_project_typed_twice_is_one() {
        let c = Config { jira_project: "ENG, eng".into(), ..Default::default() };
        assert_eq!((c.jira_project_for("/a"), c.jira_projects()), ("ENG".into(), vec!["ENG".to_string()]));
    }

    #[test]
    fn projects_have_their_own_work() {
        let mut c = Config { slack_channels: "#general".into(), linear_team: "ops".into(), ..Default::default() };
        for (k, p) in [("ENG", "/a"), ("#web", "/a"), ("slack", "/b"), ("OLD", "")] {
            c.desk.projects.insert(k.into(), p.into());
        }
        let place = |kind: &str, label: &str| c.project_for(kind, label).map(String::as_str);
        assert_eq!((place("linear", "ENG-1"), place("linear", "OLD-1"), place("linear", "X-1")), (Some("/a"), Some(""), None));
        assert_eq!((place("slack", "#Web"), place("slack", "#other")), (Some("/a"), Some("/b")));
        assert_eq!((c.team_for("/a"), c.team_for("/b")), ("ENG".into(), "OPS".into()));
        assert_eq!(c.channels(), Channels { only: vec!["general".into()], also: vec!["web".into()] });
        assert_eq!(c.teams(), ["ENG", "OPS"]);
        c.linear_team.clear();
        assert!(c.teams().is_empty(), "every team stays every team");

        c.workspaces.insert("/a".into(), WorkspaceConfig { levels: Some(Levels { issues: Level::Do, ..Default::default() }), ..Default::default() });
        assert_eq!((c.levels_for("/a").issues, c.levels_for("/a").reviews), (Level::Do, Level::Off));
        assert_eq!((c.levels_for("/b").issues, c.levels_for("").reviews), (Level::Prepare, Level::Prepare));
        c.desk.errors = Level::Do;
        assert_eq!(c.levels_for("/a").errors, Some(Level::Do), "a choice from before there were errors says nothing about them");
        c.workspaces.get_mut("/a").unwrap().levels.as_mut().unwrap().errors = Some(Level::Off);
        assert_eq!(c.levels_for("/a").errors, Some(Level::Off));
        // Settings saved before projects had their own.
        let old: WorkspaceConfig = serde_json::from_str(r#"{"setupCommand":"x","autoMerge":true}"#).unwrap();
        assert!(old.levels.is_none() && old.auto_merge && old.model.is_empty());
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 300, failure_persistence: None, ..Default::default() })]

        /// The day view leaves nothing out of a long log, also when the clock went back a little.
        #[test]
        fn a_log_is_read_whole(steps in proptest::collection::vec(-1_200_000i64..3_000_000, 1..60), wide in 1usize..6_000, from in 0u64..60_000_000, len in 0u64..60_000_000) {
            let file = std::env::temp_dir().join(format!("tota-log-{}-{:?}", std::process::id(), std::thread::current().id()));
            let (mut at, mut text, mut all) = (5_000_000i64, String::new(), vec![]);
            for s in steps {
                at = (at + s).max(0);
                all.push(at as u64);
                text += &format!("{}\n", serde_json::json!({ "at": at, "action": "a", "detail": "x".repeat(wide) }));
            }
            std::fs::write(&file, text).unwrap();
            let got: Vec<u64> = audit_between(&file, from, from + len).unwrap().iter().map(|a| a.at).collect();
            let mut want: Vec<u64> = all.iter().copied().filter(|a| (from..from + len).contains(a)).collect();
            want.sort_unstable();
            // Only if the clock never went back by more than what is allowed for.
            let back = all.iter().scan(0, |top, a| { *top = (*top).max(*a); Some(*top - a) }).max().unwrap_or(0);
            prop_assume!(back < CLOCK_SLACK);
            prop_assert_eq!(got, want);
        }
    }
}
