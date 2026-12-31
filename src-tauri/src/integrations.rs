//! Slack, Linear and GitHub, for the inbox and routines. Jira, GitLab and Sentry have their own files.

use crate::gitlab;
use crate::engine::Engine;
use crate::store::{Channels, PullRequest, Source};
use crate::util::{now_ms, run};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const EMULATOR_TOKEN: &str = "admin-service-token";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub is_member: bool,
    /// `direct` for one of the user's direct messages.
    #[serde(skip)]
    pub why: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub id: String,
    pub name: String,
}

/// People in the Slack workspace, so the user can say which one they are.
pub async fn slack_people(e: &Engine) -> Result<Vec<Person>, String> {
    let ep = slack(e).ok_or("Slack is not connected.")?;
    let mut out: Vec<Person> = vec![];
    let mut cursor = String::new();
    // Enough for 10,000 members, bots and people who left included.
    for _ in 0..50 {
        let mut q = vec![("limit", "200")];
        if !cursor.is_empty() {
            q.push(("cursor", &cursor));
        }
        let v = ep.slack_get("users.list", &q).await?;
        let humans = v["members"].as_array().into_iter().flatten().filter(|u| u["deleted"] != true && u["is_bot"] != true && u["id"] != "USLACKBOT");
        out.extend(humans.map(|u| Person { id: text(&u["id"]), name: person_name(u).unwrap_or_else(|| text(&u["id"])) }));
        cursor = text(&v["response_metadata"]["next_cursor"]);
        if cursor.is_empty() {
            break;
        }
    }
    out.sort_by_cached_key(|p| p.name.to_lowercase());
    Ok(out)
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlackMessage {
    pub channel_id: String,
    pub channel: String,
    pub ts: String,
    pub user: String,
    pub text: String,
    pub is_bot: bool,
    /// The newest message, when this is several.
    pub latest: String,
    /// Where an answer goes. Empty: into the conversation itself.
    pub thread: String,
    /// mention | direct | thread. Empty when read from a channel for a routine.
    pub why: String,
    /// The newest message in it that names the user.
    #[serde(skip)]
    pub named: String,
    /// What was said in the thread before it.
    #[serde(skip)]
    pub before: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub id: String,
    pub identifier: String,
    pub title: String,
    pub description: String,
    pub url: String,
    pub priority: i64,
    pub state: String,
    pub labels: Vec<String>,
    pub assignee: String,
    pub creator: String,
    /// As the service gives it, for example 2026-01-31T12:00:00Z.
    pub updated_at: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pr {
    pub number: u64,
    pub title: String,
    pub branch: String,
    pub url: String,
    pub author: String,
    pub is_draft: bool,
    pub checks: String,
    pub updated_at: String,
    /// Its author is in one of the user's teams.
    pub team: bool,
}

/// One tool's state. `configured` without `error` means it works.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Feed<T> {
    pub configured: bool,
    pub account: String,
    pub error: Option<String>,
    pub items: Vec<T>,
    /// Why nothing can be told to be the team's.
    pub team_note: String,
    /// What could not be looked at, when the rest could.
    pub note: String,
}

impl<T> Feed<T> {
    fn noted(self, note: String) -> Self {
        Feed { note, ..self }
    }
    fn off() -> Self {
        Feed { configured: false, account: String::new(), error: None, items: vec![], team_note: String::new(), note: String::new() }
    }
    fn from(r: Result<(String, Vec<T>), String>) -> Self {
        let (account, items, error) = match r {
            Ok((a, i)) => (a, i, None),
            Err(e) => (String::new(), vec![], Some(e)),
        };
        Feed { configured: true, account, error, items, team_note: String::new(), note: String::new() }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inbox {
    pub slack: Feed<SlackMessage>,
    pub linear: Feed<Issue>,
    pub jira: Feed<Issue>,
    pub github: Feed<Pr>,
    pub gitlab: Feed<Pr>,
    pub sentry: Feed<Issue>,
}

pub(crate) fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(5))
            .build()
            .expect("http client")
    })
}

pub(crate) struct Endpoint {
    url: String,
    token: String,
}

/// Development builds only: `TOTA_EMULATOR=http://127.0.0.1:8000` sends Slack,
/// Linear and Jira calls to a local Backlot container.
pub(crate) fn emulated() -> Option<String> {
    let url = std::env::var("TOTA_EMULATOR").ok().filter(|u| cfg!(debug_assertions) && !u.is_empty())?;
    Some(url.trim_end_matches('/').to_string())
}

pub(crate) fn slack(e: &Engine) -> Option<Endpoint> {
    if let Some(base) = emulated() {
        return Some(Endpoint { url: format!("{base}/slack/api"), token: EMULATOR_TOKEN.into() });
    }
    let token = e.secrets().slack_token;
    (!token.is_empty()).then(|| Endpoint { url: "https://slack.com/api".into(), token })
}

/// Whose token it is: a personal one (`xoxp-`, or `xoxe.xoxp-` if it expires) or a bot's.
pub fn slack_as(token: &str) -> &'static str {
    match token {
        "" => "",
        t if t.contains("xoxp-") => "user",
        _ => "bot",
    }
}

/// Connect Slack, or disconnect it with an empty token. A personal token also gives
/// tasks Slack's own tools, and says who the user is: their Slack id, or nothing for a bot.
pub async fn slack_save(e: &Engine, token: &str) -> Result<String, String> {
    let kind = slack_as(token);
    if !token.is_empty() && !["xoxp-", "xoxb-", "xoxe.xoxp-", "xoxe.xoxb-"].iter().any(|p| token.starts_with(p)) {
        return Err("That does not look like a Slack token. A personal one starts with `xoxp-`.".into());
    }
    let mut me = String::new();
    if !token.is_empty() {
        let url = emulated().map_or("https://slack.com/api".into(), |b| format!("{b}/slack/api"));
        let who = Endpoint { url, token: token.into() }.slack_get("auth.test", &[]).await?;
        if kind == "user" {
            me = text(&who["user_id"]);
        }
    }
    // The tools come and go with a personal token. First, so a problem leaves the connection as it was.
    if kind == "user" {
        use_slack_tools(e, token).await?;
    } else if slack_as(&e.secrets().slack_token) == "user"
        && let Some(tools) = e.mcp.preset("slack")
    {
        e.mcp.remove(&tools.id).await?;
    }
    e.update_secrets(|s| s.slack_token = token.into())?;
    Ok(me)
}

/// Slack's MCP server, with the token that is already saved.
pub async fn slack_tools(e: &Engine) -> Result<(), String> {
    let token = e.secrets().slack_token;
    if slack_as(&token) != "user" {
        return Err("Slack's tools need your personal token. Connect Slack again.".into());
    }
    use_slack_tools(e, &token).await
}

async fn use_slack_tools(e: &Engine, token: &str) -> Result<(), String> {
    let url = emulated().map_or("https://mcp.slack.com/mcp".into(), |b| format!("{b}/slack/mcp"));
    e.mcp.use_token("slack", "Slack", &url, token).await
}

fn linear(e: &Engine) -> Option<Endpoint> {
    if let Some(base) = emulated() {
        return Some(Endpoint { url: format!("{base}/linear/graphql"), token: EMULATOR_TOKEN.into() });
    }
    let token = e.secrets().linear_api_key;
    (!token.is_empty()).then(|| Endpoint { url: "https://api.linear.app/graphql".into(), token })
}

pub(crate) fn net_error(service: &str, e: reqwest::Error) -> String {
    if e.is_timeout() {
        format!("{service} did not respond in time.")
    } else if e.is_connect() {
        format!("Could not reach {service}. Check your connection.")
    } else {
        format!("{service}: {}", e.without_url())
    }
}

impl Endpoint {
    pub(crate) async fn slack_get(&self, method: &str, query: &[(&str, &str)]) -> Result<Value, String> {
        let req = client().get(format!("{}/{method}", self.url)).query(query);
        self.slack_send(req).await
    }

    async fn slack_send(&self, req: reqwest::RequestBuilder) -> Result<Value, String> {
        let res = req.bearer_auth(&self.token).send().await.map_err(|e| net_error("Slack", e))?;
        if res.status().as_u16() == 429 {
            return Err("Slack is rate limiting requests. Tota will try again shortly.".into());
        }
        let v: Value = res.json().await.map_err(|e| net_error("Slack", e))?;
        if v["ok"] == true {
            return Ok(v);
        }
        Err(match v["error"].as_str().unwrap_or("unknown error") {
            "invalid_auth" | "not_authed" | "account_inactive" | "token_revoked" => "Slack rejected the token. Paste a current one in Settings under Integrations.".into(),
            "missing_scope" => format!("The Slack token is missing the `{}` permission.", v["needed"].as_str().unwrap_or("?")),
            "not_in_channel" | "channel_not_found" => "Slack won't show that channel. Join it, or invite the bot, first.".into(),
            other => format!("Slack: {other}"),
        })
    }

    async fn graphql(&self, query: &str, variables: Value) -> Result<Value, String> {
        let res = client()
            .post(&self.url)
            .header("Authorization", &self.token)
            .json(&json!({ "query": query, "variables": variables }))
            .send()
            .await
            .map_err(|e| net_error("Linear", e))?;
        if matches!(res.status().as_u16(), 401 | 403) {
            return Err("Linear rejected the API key. Paste a current key in Settings.".into());
        }
        let v: Value = res.json().await.map_err(|e| net_error("Linear", e))?;
        if let Some(m) = v["errors"][0]["message"].as_str() {
            return Err(if m.to_lowercase().contains("authenticat") {
                "Linear rejected the API key. Paste a current key in Settings.".into()
            } else {
                format!("Linear: {m}")
            });
        }
        Ok(v["data"].clone())
    }
}

pub(crate) fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

pub async fn slack_channels(e: &Engine) -> Result<Vec<Channel>, String> {
    let ep = slack(e).ok_or("Slack is not connected.")?;
    match channels_of(&ep, "public_channel,private_channel").await {
        // An app that was set up without private channels still shows the others.
        Err(why) if why.contains("permission") => channels_of(&ep, "public_channel").await,
        all => all,
    }
}

async fn channels_of(ep: &Endpoint, types: &str) -> Result<Vec<Channel>, String> {
    let mut out = vec![];
    let mut cursor = String::new();
    for _ in 0..5 {
        let mut q = vec![("limit", "200"), ("exclude_archived", "true"), ("types", types)];
        if !cursor.is_empty() {
            q.push(("cursor", &cursor));
        }
        let v = ep.slack_get("conversations.list", &q).await?;
        for c in v["channels"].as_array().into_iter().flatten() {
            out.push(Channel { id: text(&c["id"]), name: text(&c["name"]), is_member: c["is_member"] == true, why: String::new() });
        }
        cursor = text(&v["response_metadata"]["next_cursor"]);
        if cursor.is_empty() {
            break;
        }
    }
    Ok(out)
}

/// Channel names as typed by a person: "#eng, incidents".
pub fn parse_channels(raw: &str) -> Vec<String> {
    raw.split([',', ' ', '\n'])
        .map(|s| s.trim().trim_start_matches('#').to_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Slack counts in seconds with a fraction.
pub fn slack_time(ts: &str) -> u64 {
    (ts.parse::<f64>().unwrap_or(0.0) * 1000.0) as u64
}

/// Looks at Slack's own text, where a mention is `<@U123>` or `<@U123|name>`.
pub(crate) fn mentions(raw: &str, user: &str) -> bool {
    !user.is_empty() && (raw.contains(&format!("<@{user}>")) || raw.contains(&format!("<@{user}|")))
}

/// The address of the Slack workspace, to link to messages.
pub async fn slack_site(e: &Engine) -> Option<String> {
    let who = slack(e)?.slack_get("auth.test", &[]).await.ok()?;
    who["url"].as_str().map(|u| u.trim_end_matches('/').to_string())
}

/// The newest messages of the chosen channels, as Slack gives them.
pub(crate) async fn slack_raw(e: &Engine, from: &Channels, limit: &str) -> Result<Vec<(Channel, Vec<Value>)>, String> {
    let ep = slack(e).ok_or("Slack is not connected.")?;
    let all = slack_channels(e).await?;
    let demo = emulated().is_some();
    let Channels { only, also } = from;
    let (own, rest): (Vec<Channel>, Vec<Channel>) = all.iter().cloned().partition(|c| also.contains(&c.name) && !only.contains(&c.name));
    let picked: Vec<Channel> = if only.is_empty() {
        rest.into_iter().filter(|c| c.is_member || demo).take(15).collect()
    } else {
        let missing: Vec<&String> = only.iter().filter(|n| !all.iter().any(|c| &c.name == *n)).collect();
        if !missing.is_empty() {
            return Err(format!("Slack channel not found: #{}", missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", #")));
        }
        rest.into_iter().filter(|c| only.contains(&c.name)).collect()
    };
    let must = picked.len();
    let mut out = vec![];
    for (i, c) in picked.into_iter().chain(own).enumerate() {
        let v = match ep.slack_get("conversations.history", &[("channel", &c.id), ("limit", limit)]).await {
            Ok(v) => v,
            // One project's channel must not hide everyone else's messages.
            Err(_) if i >= must => continue,
            Err(why) => return Err(why),
        };
        out.push((c, v["messages"].as_array().cloned().unwrap_or_default()));
    }
    Ok(out)
}

fn person_name(user: &Value) -> Option<String> {
    [&user["profile"]["display_name"], &user["real_name"], &user["name"]].iter().map(|x| text(x)).find(|s| !s.is_empty())
}

pub(crate) async fn user_name(e: &Engine, ep: &Endpoint, id: &str) -> String {
    if let Some(n) = e.slack_names.lock().unwrap().get(id) {
        return n.clone();
    }
    let name = match ep.slack_get("users.info", &[("user", id)]).await {
        Ok(v) => person_name(&v["user"]).unwrap_or_else(|| id.into()),
        // Slack knows nobody like that, and won't later either.
        Err(e) if e.contains("user_not_found") || e.contains("user_not_visible") => id.into(),
        // Not kept, so that it is asked for again once Slack is back.
        Err(_) => return id.into(),
    };
    e.slack_names.lock().unwrap().insert(id.into(), name.clone());
    name
}

/// Like `readable`, with the names of people Tota has not met yet.
pub(crate) async fn plain(e: &Engine, ep: &Endpoint, raw: &str) -> String {
    for part in raw.split("<@").skip(1) {
        let id = part.split(['>', '|']).next().unwrap_or("");
        if !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()) {
            user_name(e, ep, id).await;
        }
    }
    readable(e, raw)
}

/// Turn Slack markup (`<@U1>`, `<url|label>`, `&amp;`) into plain text.
pub(crate) fn readable(e: &Engine, raw: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(i) = rest.find('<') {
        let Some(len) = rest[i..].find('>') else { break };
        out.push_str(&rest[..i]);
        let tag = &rest[i + 1..i + len];
        let (target, label) = tag.split_once('|').unwrap_or((tag, ""));
        if let Some(id) = target.strip_prefix('@') {
            let names = e.slack_names.lock().unwrap();
            out.push('@');
            out.push_str(names.get(id).map(String::as_str).filter(|n| *n != id || label.is_empty()).unwrap_or(if label.is_empty() { id } else { label }));
        } else if target.starts_with('#') {
            out.push('#');
            out.push_str(label);
        } else if let Some(all) = target.strip_prefix('!') {
            // Everyone here, or a group: `<!here>`, `<!subteam^S1|@web>`.
            out.push_str(&if label.is_empty() { format!("@{all}") } else { label.to_string() });
        } else if label.is_empty() || label == target {
            out.push_str(target);
        } else {
            out.push_str(&format!("{label} ({target})"));
        }
        rest = &rest[i + len + 1..];
    }
    out.push_str(rest);
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

pub async fn linear_issues(e: &Engine) -> Result<(String, Vec<Issue>), String> {
    let teams = e.config().teams();
    let mut filter = json!({ "state": { "type": { "nin": ["completed", "canceled"] } } });
    if !teams.is_empty() {
        filter["team"] = json!({ "key": { "in": teams } });
    }
    issues(e, filter).await
}

/// Open issues assigned to the user, in every team.
pub async fn my_issues(e: &Engine) -> Result<Vec<Issue>, String> {
    let filter = json!({ "state": { "type": { "nin": ["completed", "canceled"] } }, "assignee": { "isMe": { "eq": true } } });
    issues(e, filter).await.map(|(_, items)| items)
}

async fn issues(e: &Engine, filter: Value) -> Result<(String, Vec<Issue>), String> {
    let ep = linear(e).ok_or("Linear is not connected.")?;
    let q = "query($filter: IssueFilter) { viewer { name } issues(first: 50, orderBy: updatedAt, filter: $filter) { nodes { \
        id identifier title description url priority updatedAt state { name } labels { nodes { name } } assignee { name } creator { name } } } }";
    let d = ep.graphql(q, json!({ "filter": filter })).await?;
    let items = d["issues"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|n| Issue {
            id: text(&n["id"]),
            identifier: text(&n["identifier"]),
            title: text(&n["title"]),
            description: text(&n["description"]),
            url: text(&n["url"]),
            priority: n["priority"].as_f64().unwrap_or(0.0) as i64,
            state: text(&n["state"]["name"]),
            labels: n["labels"]["nodes"].as_array().into_iter().flatten().map(|l| text(&l["name"])).collect(),
            assignee: text(&n["assignee"]["name"]),
            creator: text(&n["creator"]["name"]),
            updated_at: text(&n["updatedAt"]),
        })
        .collect();
    Ok((text(&d["viewer"]["name"]), items))
}

fn checks(rollup: &Value) -> String {
    let mut state = "none";
    for c in rollup.as_array().into_iter().flatten() {
        let v = c["conclusion"].as_str().filter(|s| !s.is_empty()).or(c["state"].as_str()).unwrap_or("PENDING");
        match v {
            "FAILURE" | "ERROR" | "TIMED_OUT" | "CANCELLED" | "ACTION_REQUIRED" | "STARTUP_FAILURE" => return "fail".into(),
            "SUCCESS" | "NEUTRAL" | "SKIPPED" => {
                if state == "none" {
                    state = "pass";
                }
            }
            _ => state = "pending",
        }
    }
    state.into()
}

pub async fn pull_requests(e: &Engine, workspace: &str) -> Result<Vec<Pr>, String> {
    if let Some(repo) = gitlab::here(e, Path::new(workspace)).await {
        return repo.open().await;
    }
    let raw = run(
        "gh",
        &["pr", "list", "--limit", "30", "--json", "number,title,headRefName,url,author,isDraft,statusCheckRollup,updatedAt"],
        Path::new(workspace),
    )
    .await?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    Ok(v.as_array().into_iter().flatten().map(pr).collect())
}

fn pr(p: &Value) -> Pr {
    Pr {
        number: p["number"].as_u64().unwrap_or(0),
        title: text(&p["title"]),
        branch: text(&p["headRefName"]),
        url: text(&p["url"]),
        author: text(&p["author"]["login"]),
        is_draft: p["isDraft"] == true,
        checks: checks(&p["statusCheckRollup"]),
        updated_at: text(&p["updatedAt"]),
        team: false,
    }
}

/// Every open pull request, newest first.
pub async fn all_open(e: &Engine, workspace: &str) -> Result<Vec<Pr>, String> {
    let cwd = Path::new(workspace);
    if let Some(repo) = gitlab::here(e, cwd).await {
        return repo.all_open().await;
    }
    // GitHub fails to answer when asked for the checks of very many at once.
    let args = ["pr", "list", "--limit", "1000", "--json", "number,title,headRefName,url,author,isDraft,updatedAt"];
    let (all, newest) = tokio::join!(run("gh", &args, cwd), pull_requests(e, workspace));
    let v: Value = serde_json::from_str(&all?).map_err(|e| e.to_string())?;
    let newest = newest.unwrap_or_default();
    let with_checks = |p: &Value| {
        let mut one = pr(p);
        one.checks = newest.iter().find(|n| n.number == one.number).map(|n| n.checks.clone()).unwrap_or_default();
        one
    };
    Ok(v.as_array().into_iter().flatten().map(with_checks).collect())
}

/// Who is in the user's GitHub teams, the user included. The names are in lower case.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Team {
    pub members: Vec<String>,
    /// Why there are none, or why they may be out of date.
    pub note: String,
    /// They could not be read this time.
    #[serde(skip)]
    pub failed: bool,
}

impl Team {
    pub fn has(&self, login: &str) -> bool {
        self.members.contains(&login.to_lowercase())
    }
}

/// Teams change rarely, and asking takes a request for each.
const TEAM_FOR: Duration = Duration::from_secs(600);
pub type TeamCache = tokio::sync::Mutex<Option<(Instant, Team)>>;

pub async fn github_team(cache: &TeamCache, cwd: &Path) -> Team {
    let mut cache = cache.lock().await;
    if let Some((at, team)) = &*cache
        && at.elapsed() < TEAM_FOR
    {
        return team.clone();
    }
    match read_team(cwd).await {
        Ok(team) => {
            *cache = Some((Instant::now(), team.clone()));
            team
        }
        // What was true a while ago is better than nothing, as long as it says so.
        Err(why) => Team {
            members: cache.as_ref().map(|(_, t)| t.members.clone()).unwrap_or_default(),
            failed: true,
            note: no_team(&why).into(),
        },
    }
}

/// Why the teams could not be read, with advice that works in that situation.
fn no_team(why: &str) -> &'static str {
    if why.starts_with("Could not run") {
        "Tota needs the GitHub CLI to read your teams. Install it from cli.github.com, then run `gh auth login` in a terminal."
    } else if !github_connected(why) {
        "You are not signed in to GitHub. Run `gh auth login` in a terminal."
    } else if ["scope", "403", "404"].iter().any(|w| why.contains(w)) {
        "GitHub did not let Tota read your teams. Run `gh auth refresh -s read:org` in a terminal."
    } else {
        "Your GitHub teams could not be read just now."
    }
}

async fn read_team(cwd: &Path) -> Result<Team, String> {
    let teams = run("gh", &["api", "user/teams?per_page=100", "--paginate", "--jq", r#".[] | "\(.organization.login)/teams/\(.slug)""#], cwd).await?;
    let mut asked = vec![];
    for t in teams.lines().map(str::trim).filter(|t| !t.is_empty()) {
        let (path, cwd) = (format!("orgs/{t}/members?per_page=100"), cwd.to_path_buf());
        asked.push(tokio::spawn(async move { run("gh", &["api", &path, "--paginate", "--jq", ".[].login"], &cwd).await }));
    }
    if asked.is_empty() {
        return Ok(Team { note: "You are not in a GitHub team.".into(), ..Default::default() });
    }
    let mut members = vec![];
    for one in asked {
        members.extend(one.await.map_err(|e| e.to_string())??.lines().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty()));
    }
    members.sort_unstable();
    members.dedup();
    Ok(Team { members, ..Default::default() })
}

/// A pull request the user has something to do with.
#[derive(Debug, Clone, Default)]
pub struct MyPr {
    pub pr: Pr,
    /// Someone asked for the user's review. Otherwise it is the user's own.
    pub to_review: bool,
    pub body: String,
    /// Its newest commit.
    pub head: String,
    /// APPROVED | CHANGES_REQUESTED | REVIEW_REQUIRED | ""
    pub review: String,
    pub additions: u64,
    pub deletions: u64,
    /// Its branch is in another repository.
    pub fork: bool,
    /// The review was asked of one of the user's teams, not of the user.
    pub via_team: bool,
    /// On the user's own: what reviewers still wait for.
    pub comments: Comments,
}

/// One talk with reviewers that waits for an answer.
#[derive(Debug, Clone, Default)]
pub struct Talk {
    pub id: String,
    /// The last thing said, and when.
    pub last: String,
    pub at: u64,
    pub place: String,
    pub text: String,
    /// Who started it, and where it can be read.
    pub by: String,
    pub url: String,
    pub file: String,
    pub line: Option<u32>,
    /// About the whole change.
    pub whole: bool,
    /// The user or Tota had the last word. It is still open, which is for the reviewer to change.
    pub answered: bool,
    /// Said beside a review. Nobody can settle it, so it only counts for whoever looks after the pull request.
    pub loose: bool,
}

/// Review comments nobody has settled yet, whose last word is not the user's.
#[derive(Debug, Clone, Default)]
pub struct Comments {
    pub talks: Vec<Talk>,
    pub open: u32,
    /// The last word of each, to tell whether anything was said since.
    pub ids: Vec<String>,
    /// When the newest was said.
    pub at: String,
    pub text: String,
}

pub fn github_connected(error: &str) -> bool {
    !(error.starts_with("Could not run") || error.contains("gh auth login") || error.contains("401"))
}

pub async fn has_github_remote(cwd: &Path) -> bool {
    run("git", &["remote", "get-url", "origin"], cwd).await.is_ok_and(|u| u.contains("github"))
}

/// Open pull requests in one project that wait for the user's review, and the user's own.
pub async fn my_pull_requests(cwd: &Path) -> Result<Vec<MyPr>, String> {
    // A review asked from the user's whole team also matches their own pull requests.
    let (asked, own) = tokio::join!(
        my_prs(cwd, &["--search", "review-requested:@me -author:@me draft:false sort:updated-desc"], true),
        my_prs(cwd, &["--author", "@me"], false),
    );
    let (mut asked, mut own) = (asked?, own?);
    // Not being able to read them is no reason to hide the pull requests.
    if let Ok(mut all) = open_comments(&own.iter().map(|p| (p.pr.number, p.pr.url.as_str())).collect::<Vec<_>>(), &[], cwd).await {
        own.iter_mut().for_each(|p| p.comments = all.remove(&p.pr.number).unwrap_or_default());
    }
    asked.retain(|p| !p.pr.is_draft && !own.iter().any(|o| o.pr.url == p.pr.url));
    if !asked.is_empty() {
        // When this can't be told, it counts as asked of the user, so that no one waits unseen.
        if let Ok(direct) = asked_by_name(cwd).await {
            asked.iter_mut().for_each(|p| p.via_team = !direct.contains(&p.pr.number));
        }
    }
    Ok(asked.into_iter().chain(own).collect())
}

/// The pull requests that ask the user, and not just a whole team, for a review.
async fn asked_by_name(cwd: &Path) -> Result<Vec<u64>, String> {
    let raw = run("gh", &["pr", "list", "--limit", "100", "--json", "number", "--search", "user-review-requested:@me"], cwd).await?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    Ok(v.as_array().ok_or("not a list")?.iter().filter_map(|p| p["number"].as_u64()).collect())
}

async fn open_comments(prs: &[(u64, &str)], ours: &[String], cwd: &Path) -> Result<HashMap<u64, Comments>, String> {
    let Some((owner, name)) = prs.first().and_then(|p| p.1.split_once("github.com/")).and_then(|(_, rest)| {
        let mut parts = rest.split('/');
        Some((parts.next()?.to_string(), parts.next()?.to_string()))
    }) else {
        return Ok(HashMap::new());
    };
    let who = "id url body createdAt authorAssociation author { login __typename }";
    let each: String = prs.iter().map(|(n, _)| {
        format!("p{n}: pullRequest(number: {n}) {{ latestReviews(first: 20) {{ nodes {{ {who} state }} }} comments(last: 50) {{ nodes {{ {who} }} }} reviewThreads(last: 60) {{ nodes {{ id isResolved path line comments(last: 20) {{ nodes {{ {who} }} }} }} }} }} ")
    }).collect();
    let query = format!("query=query($owner: String!, $name: String!) {{ viewer {{ login }} repository(owner: $owner, name: $name) {{ isPrivate {each}}} }}");
    let raw = run("gh", &["api", "graphql", "-f", &query, "-f", &format!("owner={owner}"), "-f", &format!("name={name}")], cwd).await?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let me = v["data"]["viewer"]["login"].as_str().unwrap_or("");
    Ok(prs.iter().map(|(n, _)| (*n, waiting(&v["data"]["repository"][format!("p{n}")], me, ours, v["data"]["repository"]["isPrivate"] == true))).collect())
}

/// Without a name in `me`, it is about everyone's open comments, also the user's own.
/// `ours` are links to what Tota said in the user's name, which is no word of theirs about what others wrote meanwhile.
fn waiting(pr: &Value, me: &str, ours: &[String], private: bool) -> Comments {
    // Anyone can comment on a public repository. Only people who may change it, and apps installed there, are listened to.
    // Into a private one nobody comes uninvited, and GitHub doesn't always say what they may do there.
    let known = |c: &Value| private || c["author"]["__typename"] == "Bot" || matches!(c["authorAssociation"].as_str(), Some("OWNER" | "MEMBER" | "COLLABORATOR"));
    let mine = |c: &Value| c["author"]["login"] == me && !me.is_empty();
    let list = |v: &Value| v["nodes"].as_array().cloned().unwrap_or_default();
    let by = |c: &Value| Talk { by: text(&c["author"]["login"]), url: text(&c["url"]), ..Default::default() };
    let mut out = Comments::default();
    let mut heard = |c: &Value| {
        out.at = text(&c["createdAt"]).max(std::mem::take(&mut out.at));
        out.ids.push(text(&c["id"]));
    };
    let (mut parts, mut talks) = (vec![], vec![]);
    for t in list(&pr["reviewThreads"]).iter().filter(|t| t["isResolved"] != true) {
        let said: Vec<Value> = list(&t["comments"]).into_iter().filter(|c| known(c) || mine(c)).collect();
        let Some(last) = said.last().filter(|_| !said.iter().all(mine)) else { continue };
        let answered = mine(last);
        if !answered {
            heard(last);
        }
        let line = t["line"].as_u64().map(|l| format!(":{l}")).unwrap_or_else(|| " (the line has changed since)".into());
        let whose = said.clone();
        let talk: Vec<String> = said.iter().map(|c| format!("{}: {}", text(&c["author"]["login"]), crate::util::truncate(text(&c["body"]).trim(), 3000))).collect();
        let (place, said) = (format!("{}{line}", text(&t["path"])), talk.join("\n\n"));
        if !answered {
            parts.push(format!("## {place}\n{said}"));
        }
        talks.push(Talk { id: text(&t["id"]), last: text(&last["id"]), at: crate::desk::iso_time(&text(&last["createdAt"])), place, text: said, answered, file: text(&t["path"]), line: t["line"].as_u64().map(|l| l as u32), ..by(&whose[0]) });
    }
    for r in list(&pr["latestReviews"]).iter().filter(|r| r["state"] == "CHANGES_REQUESTED" && known(r) && !mine(r)) {
        let body = text(&r["body"]);
        if !body.trim().is_empty() {
            heard(r);
            let said = format!("{}: {}", text(&r["author"]["login"]), crate::util::truncate(body.trim(), 3000));
            parts.push(format!("## About the whole change\n{said}"));
            talks.push(Talk { id: text(&r["id"]), last: text(&r["id"]), at: crate::desk::iso_time(&text(&r["createdAt"])), place: "About the whole change".into(), text: said, whole: true, ..by(r) });
        }
    }
    // What people say beside the lines. Bots post their reports there, and what they want changed is in their threads.
    let beside = list(&pr["comments"]);
    let until = beside.iter().filter(|c| mine(c) && !ours.contains(&text(&c["url"]))).map(|c| text(&c["createdAt"])).max().unwrap_or_default();
    let reviews = list(&pr["latestReviews"]).into_iter().filter(|r| r["state"] == "COMMENTED");
    for c in beside.into_iter().chain(reviews) {
        let body = text(&c["body"]);
        if known(&c) && !mine(&c) && c["author"]["__typename"] != "Bot" && !body.trim().is_empty() && text(&c["createdAt"]) > until {
            let said = format!("{}: {}", text(&c["author"]["login"]), crate::util::truncate(body.trim(), 3000));
            talks.push(Talk { id: text(&c["id"]), last: text(&c["id"]), at: crate::desk::iso_time(&text(&c["createdAt"])), place: "About the whole change".into(), text: said, whole: true, loose: true, ..by(&c) });
        }
    }
    out.open = parts.len() as u32;
    out.text = parts.join("\n\n");
    out.talks = talks;
    out
}

/// The open talks on one pull request, also those that wait for the reviewer. `ours`: see `waiting`.
pub async fn talks(e: &Engine, url: &str, ours: &[String], cwd: &Path) -> Result<Vec<Talk>, String> {
    if let Some(mr) = gitlab::at(e, url)? {
        return mr.talks().await;
    }
    let n = url.rsplit('/').next().and_then(|n| n.parse().ok()).ok_or("That is not a pull request.")?;
    Ok(open_comments(&[(n, url)], ours, cwd).await?.remove(&n).unwrap_or_default().talks)
}

/// Every open review comment on a pull request, whoever wrote it, for someone who reviews it. Not what was only said beside the review.
pub async fn review_talks(e: &Engine, url: &str, cwd: &Path) -> Result<Vec<Talk>, String> {
    if let Some(mr) = gitlab::at(e, url)? {
        return mr.review_talks().await;
    }
    let all = waiting(&crate::pr::threads(url, cwd).await?, "", &[], true).talks;
    Ok(all.into_iter().filter(|t| !t.loose).collect())
}

/// Answer a talk. Whether that settles it is for the reviewer to say. Gives the link to an answer that stands by itself.
pub async fn answer(e: &Engine, url: &str, t: &Talk, reply: &str, cwd: &Path) -> Result<Option<String>, String> {
    if let Some(mr) = gitlab::at(e, url)? {
        return mr.answer(t, reply).await.map(|()| None);
    }
    if t.whole {
        return run("gh", &["pr", "comment", url, "--body", reply], cwd).await.map(|link| Some(link.trim().to_string()));
    }
    let query = "query=mutation($id: ID!, $body: String!) { addPullRequestReviewThreadReply(input: { pullRequestReviewThreadId: $id, body: $body }) { comment { id } } }";
    run("gh", &["api", "graphql", "-f", query, "-f", &format!("id={}", t.id), "-f", &format!("body={reply}")], cwd).await.map(|_| None)
}

async fn my_prs(cwd: &Path, which: &[&str], to_review: bool) -> Result<Vec<MyPr>, String> {
    let fields = "number,title,headRefName,url,author,isDraft,statusCheckRollup,updatedAt,additions,deletions,reviewDecision,headRefOid,isCrossRepository,body";
    let args = [&["pr", "list", "--limit", "30", "--json", fields], which].concat();
    let raw = run("gh", &args, cwd).await?;
    let v: Value = serde_json::from_str(&raw).map_err(|_| "GitHub gave an answer Tota could not read.")?;
    let one = |p: &Value| MyPr {
        pr: pr(p),
        to_review,
        body: text(&p["body"]),
        head: text(&p["headRefOid"]),
        review: text(&p["reviewDecision"]),
        additions: p["additions"].as_u64().unwrap_or(0),
        deletions: p["deletions"].as_u64().unwrap_or(0),
        fork: p["isCrossRepository"] == true,
        via_team: false,
        comments: Comments::default(),
    };
    Ok(v.as_array().into_iter().flatten().map(one).collect())
}

pub async fn pr_status(e: &Engine, url: &str, cwd: &Path) -> Result<PullRequest, String> {
    if let Some(mr) = gitlab::at(e, url)? {
        return mr.status().await;
    }
    let raw = run("gh", &["pr", "view", url, "--json", "url,number,state,isDraft,statusCheckRollup,reviewDecision,mergeable,baseRefName,mergedAt"], cwd).await?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    Ok(PullRequest {
        url: text(&v["url"]),
        number: v["number"].as_u64().unwrap_or(0),
        state: text(&v["state"]),
        is_draft: v["isDraft"] == true,
        checks: checks(&v["statusCheckRollup"]),
        review: text(&v["reviewDecision"]),
        // It says UNKNOWN while it works that out.
        conflicts: v["mergeable"] == "CONFLICTING",
        base: text(&v["baseRefName"]),
        checked_at: now_ms(),
        merged_at: crate::desk::iso_time(&text(&v["mergedAt"])),
    })
}

pub enum Checks {
    /// Nothing to act on yet.
    Wait,
    /// Someone pushed another commit.
    Moved,
    /// The logs of what failed.
    Failed(String),
}

/// The newest commit of a pull request, if its service says so soon.
pub async fn pr_head(e: &Engine, url: &str, cwd: &Path) -> Option<String> {
    if let Some(mr) = gitlab::at(e, url).ok()? {
        return mr.head().await;
    }
    if !url.starts_with("https://") {
        return None;
    }
    let raw = crate::util::run_env("gh", &["pr", "view", url, "--json", "headRefOid"], cwd, &[], 10).await.ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    v["headRefOid"].as_str().filter(|s| !s.is_empty()).map(String::from)
}

/// Names and logs of the checks that failed on commit `sha`, or nothing if
/// the answer is about another commit or some checks are still running.
pub async fn failed_checks(e: &Engine, url: &str, sha: &str, cwd: &Path) -> Result<Checks, String> {
    if let Some(mr) = gitlab::at(e, url)? {
        return mr.failed_checks(sha, cwd).await;
    }
    let raw = run("gh", &["pr", "view", url, "--json", "headRefOid,statusCheckRollup"], cwd).await?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let rollup = v["statusCheckRollup"].as_array().cloned().unwrap_or_default();
    let is = |c: &Value| checks(&json!([c]));
    if rollup.iter().any(|c| is(c) == "pending") {
        return Ok(Checks::Wait);
    }
    let head = v["headRefOid"].as_str().unwrap_or("");
    if head != sha {
        // Right after a push GitHub can still report the commit before it. Any other commit is someone else's.
        let older = head.is_empty() || run("git", &["merge-base", "--is-ancestor", head, sha], cwd).await.is_ok();
        return Ok(if older { Checks::Wait } else { Checks::Moved });
    }
    let mut out = String::new();
    for c in rollup.iter().filter(|c| is(c) == "fail").take(4) {
        let name = c["name"].as_str().or(c["context"].as_str()).unwrap_or("check");
        out += &format!("## {name} failed\n");
        let job = c["detailsUrl"].as_str().and_then(|u| u.split("/job/").nth(1)).map(|j| j.split(['?', '/']).next().unwrap_or(j));
        let log = match job {
            Some(j) => run("gh", &["run", "view", "--job", j, "--log-failed"], cwd).await.unwrap_or_else(|e| format!("The log could not be read: {e}")),
            None => c["description"].as_str().unwrap_or("No log available.").to_string(),
        };
        out += &crate::engine::tail(&log, 6000);
        out += "\n\n";
    }
    Ok(if out.is_empty() { Checks::Wait } else { Checks::Failed(out) })
}

/// Merge a pull request, only if it still points at `sha`, in a way the repository allows.
pub async fn merge(e: &Engine, pr: &PullRequest, sha: &str, cwd: &Path) -> Result<(), String> {
    if let Some(mr) = gitlab::at(e, &pr.url)? {
        return mr.merge(sha).await;
    }
    let raw = run("gh", &["repo", "view", "--json", "mergeCommitAllowed,squashMergeAllowed"], cwd).await?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let how = if v["squashMergeAllowed"] == true {
        "--squash"
    } else if v["mergeCommitAllowed"] == true {
        "--merge"
    } else {
        "--rebase"
    };
    if pr.is_draft {
        let raw = run("gh", &["pr", "view", &pr.url, "--json", "headRefOid"], cwd).await?;
        let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        if v["headRefOid"] != sha {
            return Err("someone pushed another commit to it.".into());
        }
        run("gh", &["pr", "ready", &pr.url], cwd).await?;
    }
    run("gh", &["pr", "merge", &pr.url, how, "--match-head-commit", sha], cwd).await.map(|_| ())
}

pub async fn inbox(e: &Engine, workspace: &str) -> Inbox {
    let slack_feed = async {
        let Some(ep) = slack(e) else { return Feed::off() };
        let mut note = String::new();
        Feed::from(
            async {
                let who = ep.slack_get("auth.test", &[]).await?;
                Ok((text(&who["team"]), crate::slack::for_user(e).await?))
            }
            .await
            .map(|(team, (all, left_out))| {
                note = left_out;
                (team, all)
            }),
        )
        .noted(note)
    };
    let linear_feed = async {
        if linear(e).is_none() {
            return Feed::off();
        }
        Feed::from(linear_issues(e).await)
    };
    let jira_feed = async {
        if !crate::jira::connected(e) {
            return Feed::off();
        }
        Feed::from(crate::jira::issues(e).await)
    };
    let github_feed = async {
        let cwd = Path::new(workspace);
        if !cwd.is_dir() {
            return Feed::off();
        }
        match run("gh", &["api", "user", "--jq", ".login"], cwd).await {
            Err(m) if !github_connected(&m) => Feed::off(),
            Err(m) => Feed::from(Err(m)),
            Ok(login) => {
                if !has_github_remote(cwd).await {
                    return Feed::from(Ok((login.trim().to_string(), vec![])));
                }
                let (prs, team) = tokio::join!(all_open(e, workspace), github_team(e.desk.team(), cwd));
                let mut feed = Feed::from(prs.map(|p| (login.trim().to_string(), p)));
                feed.items.iter_mut().for_each(|p| p.team = team.has(&p.author));
                feed.team_note = team.note;
                feed
            }
        }
    };
    let gitlab_feed = async {
        if !gitlab::connected(e) {
            return Feed::off();
        }
        let items = match gitlab::here(e, Path::new(workspace)).await {
            Some(repo) => repo.all_open().await,
            None => Ok(vec![]),
        };
        Feed::from(items.map(|p| (gitlab::account(e), p)))
    };
    let sentry_feed = async {
        if !crate::sentry::connected(e) {
            return Feed::off();
        }
        Feed::from(crate::sentry::issues(e, false).await)
    };
    let (slack, linear, jira, github, gitlab, sentry) = tokio::join!(slack_feed, linear_feed, jira_feed, github_feed, gitlab_feed, sentry_feed);
    Inbox { slack, linear, jira, github, gitlab, sentry }
}

pub async fn slack_post(e: &Engine, channel: &str, thread: &str, message: &str) -> Result<(), String> {
    let ep = slack(e).ok_or("Slack is not connected.")?;
    let mut body = json!({ "channel": channel, "text": message });
    if !thread.is_empty() {
        body["thread_ts"] = json!(thread);
    }
    ep.slack_send(client().post(format!("{}/chat.postMessage", ep.url)).json(&body)).await?;
    e.slack_answered.lock().unwrap().insert(channel.into());
    Ok(())
}

pub fn slack_connected(e: &Engine) -> bool {
    slack(e).is_some()
}

pub fn linear_connected(e: &Engine) -> bool {
    linear(e).is_some()
}

/// Comment on an issue. Returns the comment's address.
pub async fn linear_comment(e: &Engine, issue: &str, body: &str) -> Result<String, String> {
    let ep = linear(e).ok_or("Linear is not connected.")?;
    let q = "mutation($id: String!, $body: String!) { commentCreate(input: { issueId: $id, body: $body }) { success comment { url } } }";
    let d = ep.graphql(q, json!({ "id": issue, "body": body })).await?;
    if d["commentCreate"]["success"] != true {
        return Err("Linear did not accept the comment.".into());
    }
    Ok(text(&d["commentCreate"]["comment"]["url"]))
}

pub struct NewIssue {
    pub url: String,
    pub identifier: String,
    pub team: String,
}

/// Create an issue in the team with this key, or in the only one there is.
pub async fn linear_create(e: &Engine, chosen: &str, title: &str, body: &str) -> Result<NewIssue, String> {
    let ep = linear(e).ok_or("Linear is not connected.")?;
    let filter = if chosen.is_empty() { json!({}) } else { json!({ "key": { "eq": chosen } }) };
    let q = "query($filter: TeamFilter) { teams(first: 50, filter: $filter) { nodes { id key } } }";
    let d = ep.graphql(q, json!({ "filter": filter })).await?;
    let teams: Vec<(String, String)> = d["teams"]["nodes"].as_array().into_iter().flatten().map(|t| (text(&t["id"]), text(&t["key"]))).collect();
    let (id, team) = match &teams[..] {
        [one] => one.clone(),
        [] if !chosen.is_empty() => return Err(format!("Linear has no team {chosen}. Check the team key in Settings under Integrations.")),
        [] => return Err("Your Linear account has no team to create issues in.".into()),
        many => {
            let keys = many.iter().take(8).map(|(_, k)| k.as_str()).collect::<Vec<_>>().join(", ");
            return Err(format!("Choose which Linear team gets new issues first, in Settings under Integrations. Yours: {keys}."));
        }
    };
    let q = "mutation($input: IssueCreateInput!) { issueCreate(input: $input) { success issue { identifier url } } }";
    let d = ep.graphql(q, json!({ "input": { "teamId": id, "title": title, "description": body } })).await?;
    let made = &d["issueCreate"];
    if made["success"] != true {
        return Err("Linear did not accept the issue.".into());
    }
    Ok(NewIssue { url: text(&made["issue"]["url"]), identifier: text(&made["issue"]["identifier"]), team })
}

async fn gh(args: &[&str], cwd: &Path) -> Result<String, String> {
    run("gh", args, cwd).await.map_err(|e| {
        if e.starts_with("Could not run") {
            "GitHub needs its command line tool. Install `gh` and sign in with `gh auth login`.".into()
        } else if e.contains("gh auth login") {
            "GitHub is not signed in. Run `gh auth login` in a terminal.".into()
        } else {
            format!("GitHub did not accept it: {e}")
        }
    })
}

/// `repo` is given to `gh`, which could otherwise pick another remote.
pub async fn github_issue(repo: &str, title: &str, body: &str, cwd: &Path) -> Result<String, String> {
    let out = gh(&["issue", "create", "--repo", repo, "--title", title, "--body", body], cwd).await?;
    Ok(out.lines().rev().find(|l| l.starts_with("https://")).unwrap_or("").trim().to_string())
}

/// Open a pull request for a branch that was pushed. Returns its address.
pub async fn open_pr(e: &Engine, title: &str, body: &str, base: &str, branch: &str, draft: bool, cwd: &Path) -> Result<String, String> {
    if let Some(repo) = gitlab::here(e, cwd).await {
        return repo.create(title, body, base, branch, draft).await.map_err(|why| format!("The branch was pushed, but the merge request could not be opened. {why}"));
    }
    let mut args = vec!["pr", "create", "--title", title, "--body", body, "--base", base, "--head", branch];
    if draft {
        args.push("--draft");
    }
    let out = run("gh", &args, cwd).await.map_err(|e| format!("The branch was pushed, but GitHub refused the pull request: {e}"))?;
    Ok(out.lines().rev().find(|l| l.starts_with("https://")).unwrap_or(out.trim()).trim().to_string())
}

/// Replace the description of a pull request that is open.
pub async fn describe_pr(e: &Engine, url: &str, body: &str, cwd: &Path) -> Result<(), String> {
    if let Some(mr) = gitlab::at(e, url)? {
        return mr.describe(body).await;
    }
    let at = crate::pr::place(url)?;
    let path = format!("repos/{}/pulls/{}", at.repo, at.number);
    gh(&["api", "--hostname", &at.host, "-X", "PATCH", &path, "-f", &format!("body={body}")], cwd).await.map(|_| ())
}

/// What the description of a pull request on GitHub says now.
pub async fn pr_body(url: &str, cwd: &Path) -> Result<String, String> {
    let raw = gh(&["pr", "view", url, "--json", "body"], cwd).await?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    v["body"].as_str().map(String::from).ok_or_else(|| "GitHub gave no description.".into())
}

pub async fn review_pr(e: &Engine, src: &Source, body: &str, cwd: &Path) -> Result<(), String> {
    if let Some(mr) = gitlab::at(e, &src.url)? {
        return mr.comment(body).await;
    }
    let number = src.id.as_str();
    gh(&["pr", "review", number, "--comment", "--body", body], cwd).await.map(|_| ())
}

pub async fn report_back(e: &Engine, src: &Source, message: &str) -> Result<(), String> {
    match src.kind.as_str() {
        "slack" => slack_post(e, &src.channel, &src.ts, message).await,
        "linear" => linear_comment(e, &src.id, message).await.map(|_| ()),
        "sentry" => crate::sentry::comment(e, &src.id, message).await,
        "jira" => crate::jira::comment(e, &src.id, &src.label, message).await.map(|_| ()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_which_comments_wait_for_the_user() {
        let c = |id: &str, who: &str, role: &str, at: &str| json!({ "id": id, "url": format!("https://x/{id}"), "body": "Hi", "createdAt": at, "authorAssociation": role, "author": { "login": who, "__typename": if role == "BOT" { "Bot" } else { "User" } } });
        let mut review = c("r1", "lena", "MEMBER", "5");
        review["state"] = json!("COMMENTED");
        let pr = json!({
            "latestReviews": { "nodes": [review] },
            "comments": { "nodes": [c("a", "maya", "MEMBER", "1"), c("b", "me", "OWNER", "2"), c("d", "maya", "MEMBER", "3"), c("e", "bot", "BOT", "3"), c("f", "eve", "NONE", "3"), c("ours", "me", "OWNER", "4")] },
            "reviewThreads": { "nodes": [
                { "id": "T1", "comments": { "nodes": [c("t1", "maya", "MEMBER", "1")] } },
                { "id": "T2", "comments": { "nodes": [c("t2", "maya", "MEMBER", "1"), c("t3", "me", "OWNER", "2")] } },
                { "id": "T3", "comments": { "nodes": [c("t4", "me", "OWNER", "2")] } },
            ] },
        });
        let ours = ["https://x/ours".to_string()];
        let of = |c: &Comments| c.talks.iter().map(|t| (t.id.clone(), t.answered, t.loose)).collect::<Vec<_>>();
        let is = |id: &str, answered, loose| (id.to_string(), answered, loose);
        // What came in before Tota's own answer was posted still counts.
        let all = waiting(&pr, "me", &ours, false);
        assert_eq!(of(&all), [is("T1", false, false), is("T2", true, false), is("d", false, true), is("r1", false, true)]);
        assert_eq!((all.open, all.ids.len()), (1, 1), "the morning screen only counts review comments");
        // The user's own answer settles what was said beside the lines.
        assert_eq!(of(&waiting(&pr, "me", &[], false)).len(), 3);
        // Someone who reviews it goes through every open one, also their own and a stranger's. None can be settled by an answer.
        let every = waiting(&pr, "", &[], true);
        assert_eq!(every.talks.iter().filter(|t| !t.loose).map(|t| (t.id.as_str(), t.by.as_str(), t.url.as_str(), t.answered)).collect::<Vec<_>>(), [("T1", "maya", "https://x/t1", false), ("T2", "maya", "https://x/t2", false), ("T3", "me", "https://x/t4", false)]);
        // In a private repository everyone is known.
        assert!(of(&waiting(&pr, "me", &ours, true)).contains(&is("f", false, true)));
    }

    #[test]
    fn team_advice_fits_the_problem() {
        for (why, advice) in [
            ("Could not run `gh`: No such file or directory (os error 2)", "cli.github.com"),
            ("To get started with GitHub CLI, please run:  gh auth login", "Run `gh auth login`"),
            ("gh: Bad credentials (HTTP 401)", "Run `gh auth login`"),
            ("gh: Resource not accessible by personal access token (HTTP 403)", "read:org"),
            ("gh: Not Found (HTTP 404)\nThis API operation needs the \"read:org\" scope.", "read:org"),
            ("error connecting to api.github.com", "just now"),
        ] {
            assert!(no_team(why).contains(advice), "{why}: {}", no_team(why));
        }
    }

    #[test]
    fn check_rollups() {
        assert_eq!(checks(&json!([])), "none");
        assert_eq!(checks(&json!([{"conclusion":"SUCCESS"},{"conclusion":"","status":"IN_PROGRESS"}])), "pending");
        assert_eq!(checks(&json!([{"state":"PENDING"},{"conclusion":"FAILURE"}])), "fail");
        assert_eq!(checks(&json!([{"conclusion":"SUCCESS"},{"conclusion":"SKIPPED"}])), "pass");
        assert_eq!(checks(&json!([{"state":"PENDING"},{"conclusion":"SUCCESS"}])), "pending");
    }

    #[test]
    fn mentions_match_the_whole_id() {
        assert!(mentions("hey <@U1> look", "U1") && mentions("<@U1|maya>", "U1"));
        assert!(!mentions("<@U12> look", "U1") && !mentions("U1 @U1", "U1") && !mentions("<@>", ""));
    }

    #[test]
    fn channels() {
        assert_eq!(parse_channels("#Eng, incidents  #x"), ["eng", "incidents", "x"]);
    }
}
