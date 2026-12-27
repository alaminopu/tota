use serde::{Deserialize, Serialize};
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlackChannel {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlackMessage {
    pub channel_id: String,
    pub channel_name: String,
    pub ts: String,
    pub user: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinearIssue {
    pub id: String,
    pub identifier: String,
    pub title: String,
    pub description: String,
    pub priority: i64,
    pub state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BacklotRepo {
    pub full_name: String,
    pub description: String,
    pub html_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BacklotPr {
    pub repo: String,
    pub number: u64,
    pub title: String,
    pub state: String,
    pub html_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BacklotSnapshot {
    pub connected: bool,
    pub base_url: String,
    pub slack_count: u64,
    pub linear_count: u64,
    pub github_count: u64,
    pub channels: Vec<SlackChannel>,
    pub messages: Vec<SlackMessage>,
    pub issues: Vec<LinearIssue>,
    pub repos: Vec<BacklotRepo>,
    pub pull_requests: Vec<BacklotPr>,
}

async fn curl_json(
    method: &str,
    url: &str,
    auth_header: Option<&str>,
    body: Option<&str>,
) -> Option<serde_json::Value> {
    let mut cmd = Command::new("curl");
    cmd.args(["-sS", "--max-time", "4", "-X", method]);
    if let Some(auth) = auth_header {
        cmd.args(["-H", &format!("Authorization: {auth}")]);
    }
    if let Some(payload) = body {
        cmd.args(["-H", "Content-Type: application/json", "-d", payload]);
    }
    cmd.arg(url);

    let output = cmd.output().await.ok()?;
    if !output.status.success() {
        return None;
    }
    serde_json::from_slice(&output.stdout).ok()
}

pub async fn fetch_snapshot(base_url: &str, token: &str) -> BacklotSnapshot {
    let base = base_url.trim_end_matches('/');
    let health = curl_json("GET", &format!("{base}/health"), None, None).await;

    let Some(h) = health else {
        return BacklotSnapshot {
            connected: false,
            base_url: base.to_string(),
            slack_count: 0,
            linear_count: 0,
            github_count: 0,
            channels: vec![],
            messages: vec![],
            issues: vec![],
            repos: vec![],
            pull_requests: vec![],
        };
    };

    let by_source = h.get("by_source");
    let slack_count = by_source
        .and_then(|b| b.get("slack"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let linear_count = by_source
        .and_then(|b| b.get("linear"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    let github_count = by_source
        .and_then(|b| b.get("github"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    let bearer = format!("Bearer {token}");

    // 1. Slack channels + recent messages
    let mut channels = vec![];
    let mut messages = vec![];
    if let Some(ch_res) = curl_json(
        "GET",
        &format!("{base}/slack/api/conversations.list?limit=12"),
        Some(&bearer),
        None,
    )
    .await
    {
        if let Some(arr) = ch_res.get("channels").and_then(|c| c.as_array()) {
            for ch in arr {
                let Some(id) = ch.get("id").and_then(|v| v.as_str()) else {
                    continue;
                };
                let name = ch
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("channel")
                    .to_string();
                channels.push(SlackChannel {
                    id: id.to_string(),
                    name,
                });
            }
        }
    }

    for ch in channels.iter().take(4) {
        if let Some(hist) = curl_json(
            "GET",
            &format!("{base}/slack/api/conversations.history?channel={}&limit=4", ch.id),
            Some(&bearer),
            None,
        )
        .await
        {
            if let Some(arr) = hist.get("messages").and_then(|m| m.as_array()) {
                for m in arr {
                    let text = m
                        .get("text")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if text.is_empty() {
                        continue;
                    }
                    messages.push(SlackMessage {
                        channel_id: ch.id.clone(),
                        channel_name: ch.name.clone(),
                        ts: m.get("ts").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                        user: m
                            .get("user")
                            .and_then(|v| v.as_str())
                            .unwrap_or("user")
                            .to_string(),
                        text,
                    });
                }
            }
        }
    }

    // 2. Linear GraphQL issues (Linear API expects raw token without "Bearer ")
    let mut issues = vec![];
    let linear_query = serde_json::json!({
        "query": "{ issues(first: 12) { nodes { id identifier title description priority state { name } } } }"
    })
    .to_string();

    if let Some(lin_res) = curl_json(
        "POST",
        &format!("{base}/linear/graphql"),
        Some(token),
        Some(&linear_query),
    )
    .await
    {
        if let Some(nodes) = lin_res
            .get("data")
            .and_then(|d| d.get("issues"))
            .and_then(|i| i.get("nodes"))
            .and_then(|n| n.as_array())
        {
            for n in nodes {
                issues.push(LinearIssue {
                    id: n.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    identifier: n
                        .get("identifier")
                        .and_then(|v| v.as_str())
                        .unwrap_or("LIN")
                        .to_string(),
                    title: n
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    description: n
                        .get("description")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    priority: n.get("priority").and_then(|v| v.as_i64()).unwrap_or(0),
                    state: n
                        .get("state")
                        .and_then(|s| s.get("name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Backlog")
                        .to_string(),
                });
            }
        }
    }

    // 3. GitHub repos & pull requests
    let mut repos = vec![];
    let mut pull_requests = vec![];
    if let Some(gh_repos) = curl_json(
        "GET",
        &format!("{base}/github/user/repos"),
        Some(&bearer),
        None,
    )
    .await
    {
        if let Some(arr) = gh_repos.as_array() {
            for r in arr.iter().take(6) {
                let full_name = r
                    .get("full_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if full_name.is_empty() {
                    continue;
                }
                repos.push(BacklotRepo {
                    full_name: full_name.clone(),
                    description: r
                        .get("description")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    html_url: r
                        .get("html_url")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                });

                if let Some(prs) = curl_json(
                    "GET",
                    &format!("{base}/github/repos/{full_name}/pulls?state=all"),
                    Some(&bearer),
                    None,
                )
                .await
                {
                    if let Some(pr_arr) = prs.as_array() {
                        for p in pr_arr.iter().take(5) {
                            pull_requests.push(BacklotPr {
                                repo: full_name.clone(),
                                number: p.get("number").and_then(|v| v.as_u64()).unwrap_or(0),
                                title: p
                                    .get("title")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                state: p
                                    .get("state")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("open")
                                    .to_string(),
                                html_url: p
                                    .get("html_url")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                            });
                        }
                    }
                }
            }
        }
    }

    BacklotSnapshot {
        connected: true,
        base_url: base.to_string(),
        slack_count,
        linear_count,
        github_count,
        channels,
        messages,
        issues,
        repos,
        pull_requests,
    }
}

pub async fn post_slack_message(
    base_url: &str,
    token: &str,
    channel: &str,
    text: &str,
    thread_ts: Option<&str>,
) -> Result<String, String> {
    let base = base_url.trim_end_matches('/');
    let mut payload = serde_json::json!({
        "channel": channel,
        "text": text,
    });
    if let Some(ts) = thread_ts {
        if !ts.is_empty() {
            payload["thread_ts"] = serde_json::json!(ts);
        }
    }
    let bearer = format!("Bearer {token}");
    let res = curl_json(
        "POST",
        &format!("{base}/slack/api/chat.postMessage"),
        Some(&bearer),
        Some(&payload.to_string()),
    )
    .await
    .ok_or_else(|| "Failed contacting Backlot Slack API".to_string())?;

    if res.get("ok").and_then(|v| v.as_bool()) == Some(true) {
        Ok(res
            .get("ts")
            .and_then(|v| v.as_str())
            .unwrap_or("ok")
            .to_string())
    } else {
        Err(res
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("Slack postMessage failed")
            .to_string())
    }
}

pub async fn create_backlot_pr(
    base_url: &str,
    token: &str,
    repo_full_name: &str,
    title: &str,
    body: &str,
    head: &str,
    base_branch: &str,
) -> Result<BacklotPr, String> {
    let base = base_url.trim_end_matches('/');
    let payload = serde_json::json!({
        "title": title,
        "body": body,
        "head": head,
        "base": base_branch,
    })
    .to_string();
    let bearer = format!("Bearer {token}");
    let res = curl_json(
        "POST",
        &format!("{base}/github/repos/{repo_full_name}/pulls"),
        Some(&bearer),
        Some(&payload),
    )
    .await
    .ok_or_else(|| "Failed contacting Backlot GitHub API".to_string())?;

    if let Some(num) = res.get("number").and_then(|v| v.as_u64()) {
        Ok(BacklotPr {
            repo: repo_full_name.to_string(),
            number: num,
            title: res
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or(title)
                .to_string(),
            state: res
                .get("state")
                .and_then(|v| v.as_str())
                .unwrap_or("open")
                .to_string(),
            html_url: res
                .get("html_url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        })
    } else {
        Err(res
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("Backlot PR creation failed")
            .to_string())
    }
}
