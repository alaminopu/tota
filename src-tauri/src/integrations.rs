//! Slack, Linear and GitHub, for the inbox and routines.

use crate::engine::Engine;
use crate::store::{PullRequest, Source};
use crate::util::{now_ms, run};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

const EMULATOR_TOKEN: &str = "admin-service-token";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub is_member: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    pub id: String,
    pub name: String,
}

/// People in the Slack workspace, so the user can say which one they are.
pub async fn slack_people(_e: &Engine) -> Result<Vec<Person>, String> {
    Ok(vec![])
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
}

/// One tool's state. `configured` without `error` means it works.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Feed<T> {
    pub configured: bool,
    pub account: String,
    pub error: Option<String>,
    pub items: Vec<T>,
}

impl<T> Feed<T> {
    fn off() -> Self {
        Feed { configured: false, account: String::new(), error: None, items: vec![] }
    }
    fn from(r: Result<(String, Vec<T>), String>) -> Self {
        let (account, items, error) = match r {
            Ok((a, i)) => (a, i, None),
            Err(e) => (String::new(), vec![], Some(e)),
        };
        Feed { configured: true, account, error, items }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inbox {
    pub slack: Feed<SlackMessage>,
    pub linear: Feed<Issue>,
    pub github: Feed<Pr>,
}

fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(5))
            .build()
            .expect("http client")
    })
}

struct Endpoint {
    url: String,
    token: String,
}

/// Development builds only: `TOTA_EMULATOR=http://127.0.0.1:8000` sends Slack
/// and Linear calls to a local Backlot container.
fn emulated() -> Option<String> {
    let url = std::env::var("TOTA_EMULATOR").ok().filter(|u| cfg!(debug_assertions) && !u.is_empty())?;
    Some(url.trim_end_matches('/').to_string())
}

fn slack(e: &Engine) -> Option<Endpoint> {
    if let Some(base) = emulated() {
        return Some(Endpoint { url: format!("{base}/slack/api"), token: EMULATOR_TOKEN.into() });
    }
    let token = e.secrets().slack_token;
    (!token.is_empty()).then(|| Endpoint { url: "https://slack.com/api".into(), token })
}

fn linear(e: &Engine) -> Option<Endpoint> {
    if let Some(base) = emulated() {
        return Some(Endpoint { url: format!("{base}/linear/graphql"), token: EMULATOR_TOKEN.into() });
    }
    let token = e.secrets().linear_api_key;
    (!token.is_empty()).then(|| Endpoint { url: "https://api.linear.app/graphql".into(), token })
}

fn net_error(service: &str, e: reqwest::Error) -> String {
    if e.is_timeout() {
        format!("{service} did not respond in time.")
    } else if e.is_connect() {
        format!("Could not reach {service}. Check your connection.")
    } else {
        format!("{service}: {}", e.without_url())
    }
}

impl Endpoint {
    async fn slack_get(&self, method: &str, query: &[(&str, &str)]) -> Result<Value, String> {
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
            "invalid_auth" | "not_authed" | "account_inactive" | "token_revoked" => "Slack rejected the token. Paste a current bot token in Settings.".into(),
            "missing_scope" => format!("The Slack token is missing the `{}` permission.", v["needed"].as_str().unwrap_or("?")),
            "not_in_channel" | "channel_not_found" => "Invite the Slack bot to that channel first.".into(),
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

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

pub async fn slack_channels(e: &Engine) -> Result<Vec<Channel>, String> {
    let ep = slack(e).ok_or("Slack is not connected.")?;
    let mut out = vec![];
    let mut cursor = String::new();
    for _ in 0..5 {
        let mut q = vec![("limit", "200"), ("exclude_archived", "true"), ("types", "public_channel")];
        if !cursor.is_empty() {
            q.push(("cursor", &cursor));
        }
        let v = ep.slack_get("conversations.list", &q).await?;
        for c in v["channels"].as_array().into_iter().flatten() {
            out.push(Channel { id: text(&c["id"]), name: text(&c["name"]), is_member: c["is_member"] == true });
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

pub async fn slack_messages(e: &Engine, only: &[String]) -> Result<Vec<SlackMessage>, String> {
    let ep = slack(e).ok_or("Slack is not connected.")?;
    let all = slack_channels(e).await?;
    let demo = emulated().is_some();
    let picked: Vec<Channel> = if only.is_empty() {
        all.into_iter().filter(|c| c.is_member || demo).take(8).collect()
    } else {
        let missing: Vec<&String> = only.iter().filter(|n| !all.iter().any(|c| &c.name == *n)).collect();
        if !missing.is_empty() {
            return Err(format!("Slack channel not found: #{}", missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", #")));
        }
        all.into_iter().filter(|c| only.contains(&c.name)).collect()
    };
    let mut out = vec![];
    for c in picked {
        let v = ep.slack_get("conversations.history", &[("channel", &c.id), ("limit", "15")]).await?;
        for m in v["messages"].as_array().into_iter().flatten() {
            let body = text(&m["text"]);
            if body.trim().is_empty() || matches!(m["subtype"].as_str(), Some("channel_join" | "channel_leave")) {
                continue;
            }
            let user = match m["user"].as_str() {
                Some(u) => user_name(e, &ep, u).await,
                None => text(&m["username"]),
            };
            out.push(SlackMessage {
                channel_id: c.id.clone(),
                channel: c.name.clone(),
                ts: text(&m["ts"]),
                user,
                text: readable(e, &body),
                is_bot: m["bot_id"].is_string(),
            });
        }
    }
    out.sort_by(|a, b| b.ts.partial_cmp(&a.ts).unwrap_or(std::cmp::Ordering::Equal));
    Ok(out)
}

async fn user_name(e: &Engine, ep: &Endpoint, id: &str) -> String {
    if let Some(n) = e.slack_names.lock().unwrap().get(id) {
        return n.clone();
    }
    let name = match ep.slack_get("users.info", &[("user", id)]).await {
        Ok(v) => {
            let p = &v["user"];
            [&p["profile"]["display_name"], &p["real_name"], &p["name"]]
                .iter()
                .map(|x| text(x))
                .find(|s| !s.is_empty())
                .unwrap_or_else(|| id.into())
        }
        Err(_) => id.into(),
    };
    e.slack_names.lock().unwrap().insert(id.into(), name.clone());
    name
}

/// Turn Slack markup (`<@U1>`, `<url|label>`, `&amp;`) into plain text.
fn readable(e: &Engine, raw: &str) -> String {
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
            out.push_str(names.get(id).map(String::as_str).unwrap_or(if label.is_empty() { id } else { label }));
        } else if target.starts_with('#') {
            out.push('#');
            out.push_str(label);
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
    let ep = linear(e).ok_or("Linear is not connected.")?;
    let team = e.config().linear_team.trim().to_uppercase();
    let mut filter = json!({ "state": { "type": { "nin": ["completed", "canceled"] } } });
    if !team.is_empty() {
        filter["team"] = json!({ "key": { "eq": team } });
    }
    let q = "query($filter: IssueFilter) { viewer { name } issues(first: 50, orderBy: updatedAt, filter: $filter) { nodes { \
        id identifier title description url priority updatedAt state { name } labels { nodes { name } } assignee { name } } } }";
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

pub async fn pull_requests(workspace: &str) -> Result<Vec<Pr>, String> {
    let raw = run(
        "gh",
        &["pr", "list", "--limit", "30", "--json", "number,title,headRefName,url,author,isDraft,statusCheckRollup,updatedAt"],
        Path::new(workspace),
    )
    .await?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .map(|p| Pr {
            number: p["number"].as_u64().unwrap_or(0),
            title: text(&p["title"]),
            branch: text(&p["headRefName"]),
            url: text(&p["url"]),
            author: text(&p["author"]["login"]),
            is_draft: p["isDraft"] == true,
            checks: checks(&p["statusCheckRollup"]),
            updated_at: text(&p["updatedAt"]),
        })
        .collect())
}

pub async fn pr_status(url: &str, cwd: &Path) -> Result<PullRequest, String> {
    let raw = run("gh", &["pr", "view", url, "--json", "url,number,state,isDraft,statusCheckRollup,reviewDecision"], cwd).await?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    Ok(PullRequest {
        url: text(&v["url"]),
        number: v["number"].as_u64().unwrap_or(0),
        state: text(&v["state"]),
        is_draft: v["isDraft"] == true,
        checks: checks(&v["statusCheckRollup"]),
        review: text(&v["reviewDecision"]),
        checked_at: now_ms(),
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

/// Names and logs of the checks that failed on commit `sha`, or nothing if
/// GitHub's answer is about another commit or some checks are still running.
pub async fn failed_checks(url: &str, sha: &str, cwd: &Path) -> Result<Checks, String> {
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
pub async fn merge(pr: &PullRequest, sha: &str, cwd: &Path) -> Result<(), String> {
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
    let watched = parse_channels(&e.config().slack_channels);
    let slack_feed = async {
        let Some(ep) = slack(e) else { return Feed::off() };
        Feed::from(
            async {
                let who = ep.slack_get("auth.test", &[]).await?;
                Ok((text(&who["team"]), slack_messages(e, &watched).await?))
            }
            .await,
        )
    };
    let linear_feed = async {
        if linear(e).is_none() {
            return Feed::off();
        }
        Feed::from(linear_issues(e).await)
    };
    let github_feed = async {
        let cwd = Path::new(workspace);
        if !cwd.is_dir() {
            return Feed::off();
        }
        match run("gh", &["api", "user", "--jq", ".login"], cwd).await {
            Err(m) if m.starts_with("Could not run") => Feed::off(),
            Err(m) if m.contains("gh auth login") || m.contains("401") => Feed::off(),
            Err(m) => Feed::from(Err(m)),
            Ok(login) => {
                let has_remote = run("git", &["remote", "get-url", "origin"], cwd).await.is_ok_and(|u| u.contains("github"));
                let prs = if has_remote { pull_requests(workspace).await } else { Ok(vec![]) };
                Feed::from(prs.map(|p| (login.trim().to_string(), p)))
            }
        }
    };
    let (slack, linear, github) = tokio::join!(slack_feed, linear_feed, github_feed);
    Inbox { slack, linear, github }
}

pub async fn slack_post(e: &Engine, channel: &str, thread: &str, message: &str) -> Result<(), String> {
    let ep = slack(e).ok_or("Slack is not connected.")?;
    let mut body = json!({ "channel": channel, "text": message });
    if !thread.is_empty() {
        body["thread_ts"] = json!(thread);
    }
    ep.slack_send(client().post(format!("{}/chat.postMessage", ep.url)).json(&body)).await.map(|_| ())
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

/// Create an issue in the chosen team, or in the only one there is.
pub async fn linear_create(e: &Engine, title: &str, body: &str) -> Result<NewIssue, String> {
    let ep = linear(e).ok_or("Linear is not connected.")?;
    let chosen = e.config().linear_team.trim().to_uppercase();
    let filter = if chosen.is_empty() { json!({}) } else { json!({ "key": { "eq": chosen } }) };
    let q = "query($filter: TeamFilter) { teams(first: 50, filter: $filter) { nodes { id key } } }";
    let d = ep.graphql(q, json!({ "filter": filter })).await?;
    let teams: Vec<(String, String)> = d["teams"]["nodes"].as_array().into_iter().flatten().map(|t| (text(&t["id"]), text(&t["key"]))).collect();
    let (id, team) = match &teams[..] {
        [one] => one.clone(),
        [] if !chosen.is_empty() => return Err(format!("Linear has no team {chosen}. Check the team key on the Integrations page.")),
        [] => return Err("Your Linear account has no team to create issues in.".into()),
        many => {
            let keys = many.iter().take(8).map(|(_, k)| k.as_str()).collect::<Vec<_>>().join(", ");
            return Err(format!("Choose which Linear team gets new issues first, on the Integrations page. Yours: {keys}."));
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

pub async fn review_pr(number: &str, body: &str, cwd: &Path) -> Result<(), String> {
    gh(&["pr", "review", number, "--comment", "--body", body], cwd).await.map(|_| ())
}

pub async fn report_back(e: &Engine, src: &Source, message: &str) -> Result<(), String> {
    match src.kind.as_str() {
        "slack" => slack_post(e, &src.channel, &src.ts, message).await,
        "linear" => linear_comment(e, &src.id, message).await.map(|_| ()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_rollups() {
        assert_eq!(checks(&json!([])), "none");
        assert_eq!(checks(&json!([{"conclusion":"SUCCESS"},{"conclusion":"","status":"IN_PROGRESS"}])), "pending");
        assert_eq!(checks(&json!([{"state":"PENDING"},{"conclusion":"FAILURE"}])), "fail");
        assert_eq!(checks(&json!([{"conclusion":"SUCCESS"},{"conclusion":"SKIPPED"}])), "pass");
        assert_eq!(checks(&json!([{"state":"PENDING"},{"conclusion":"SUCCESS"}])), "pending");
    }

    #[test]
    fn channels() {
        assert_eq!(parse_channels("#Eng, incidents  #x"), ["eng", "incidents", "x"]);
    }
}
