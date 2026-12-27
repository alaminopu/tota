use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitFileChange {
    pub status: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequestItem {
    pub number: u64,
    pub title: String,
    pub state: String,
    pub head_ref_name: String,
    pub url: String,
    pub author: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSnapshot {
    pub path: String,
    pub name: String,
    pub is_git: bool,
    pub branch: Option<String>,
    pub remote_url: Option<String>,
    pub head_sha: Option<String>,
    pub changes: Vec<GitFileChange>,
    pub diff: String,
    pub gh_available: bool,
    pub open_prs: Vec<PullRequestItem>,
    pub agents_md: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryRule {
    pub id: String,
    pub rule: String,
    pub scope: String,
    pub created_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutineItem {
    pub id: String,
    pub title: String,
    pub trigger_source: String,
    pub instruction: String,
    pub enabled: bool,
    pub shadow_mode: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedRun {
    pub id: String,
    pub title: String,
    pub mode: String,
    pub workspace: String,
    pub status: String,
    pub created_at: u64,
    pub sha_at_run: Option<String>,
    pub messages: Vec<PersistedMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersistedMessage {
    pub id: String,
    pub role: String,
    pub text: String,
    pub meta: Option<String>,
    pub tool_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TotaState {
    pub active_workspace: String,
    pub recent_workspaces: Vec<String>,
    pub memory: Vec<MemoryRule>,
    pub routines: Vec<RoutineItem>,
    pub runs: Vec<PersistedRun>,
    #[serde(default = "default_backlot_url")]
    pub backlot_url: String,
    #[serde(default = "default_backlot_token")]
    pub backlot_token: String,
    #[serde(default = "default_integration_mode")]
    pub integration_mode: String,
    #[serde(default)]
    pub slack_webhook: String,
    #[serde(default = "default_slack_channels")]
    pub slack_channels: String,
    #[serde(default)]
    pub linear_api_key: String,
    #[serde(default)]
    pub linear_team: String,
    #[serde(default = "default_github_base")]
    pub github_base_branch: String,
    #[serde(default = "default_true")]
    pub github_draft_default: bool,
    #[serde(default = "default_daily_cap")]
    pub daily_cap_usd: f64,
    #[serde(default = "default_max_steps")]
    pub max_steps_per_run: u32,
    #[serde(default = "default_true")]
    pub plan_gate_sensitive: bool,
}

fn default_backlot_url() -> String {
    "http://127.0.0.1:8000".to_string()
}
fn default_backlot_token() -> String {
    "admin-service-token".to_string()
}
fn default_integration_mode() -> String {
    "backlot".to_string()
}
fn default_slack_channels() -> String {
    "#general, #eng-incidents".to_string()
}
fn default_github_base() -> String {
    "main".to_string()
}
fn default_daily_cap() -> f64 {
    25.0
}
fn default_max_steps() -> u32 {
    15
}
fn default_true() -> bool {
    true
}

fn state_file_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".tota").join("state.json")
}

pub fn default_state() -> TotaState {
    let cwd = std::env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| ".".to_string());

    TotaState {
        active_workspace: cwd.clone(),
        recent_workspaces: vec![cwd],
        memory: vec![],
        routines: vec![
            RoutineItem {
                id: "r-slack".to_string(),
                title: "Slack mention -> Linear context -> Draft PR".to_string(),
                trigger_source: "Slack".to_string(),
                instruction: "Read the Slack thread, look up any referenced Linear issue, run tests, and pause before opening a PR.".to_string(),
                enabled: false,
                shadow_mode: true,
            },
            RoutineItem {
                id: "r-pr".to_string(),
                title: "Open GitHub PR -> Security & logic review".to_string(),
                trigger_source: "GitHub".to_string(),
                instruction: "Audit changed files for bugs, auth issues, and missing tests, then stage comments for review.".to_string(),
                enabled: false,
                shadow_mode: true,
            },
        ],
        runs: vec![],
        backlot_url: default_backlot_url(),
        backlot_token: default_backlot_token(),
        integration_mode: default_integration_mode(),
        slack_webhook: String::new(),
        slack_channels: default_slack_channels(),
        linear_api_key: String::new(),
        linear_team: String::new(),
        github_base_branch: default_github_base(),
        github_draft_default: true,
        daily_cap_usd: default_daily_cap(),
        max_steps_per_run: default_max_steps(),
        plan_gate_sensitive: true,
    }
}

pub fn load_state() -> TotaState {
    let path = state_file_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(parsed) = serde_json::from_str::<TotaState>(&raw) {
            return parsed;
        }
    }
    default_state()
}

pub fn save_state(state: &TotaState) -> Result<(), String> {
    let path = state_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed creating ~/.tota: {e}"))?;
    }
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| format!("Failed serializing state: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("Failed writing state: {e}"))
}

async fn run_cmd(bin: &str, args: &[&str], cwd: &str) -> Option<String> {
    let output = Command::new(bin)
        .args(args)
        .current_dir(cwd)
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).to_string())
}

pub async fn inspect_workspace(cwd: &str) -> WorkspaceSnapshot {
    // Resolve to git repo root when inside a subfolder (e.g. src-tauri during tauri dev)
    let resolved_path = run_cmd("git", &["rev-parse", "--show-toplevel"], cwd)
        .await
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| cwd.to_string());
    let cwd = resolved_path.as_str();

    let name = Path::new(cwd)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(cwd)
        .to_string();

    let is_git = run_cmd("git", &["rev-parse", "--is-inside-work-tree"], cwd)
        .await
        .map(|s| s.trim() == "true")
        .unwrap_or(false);

    let branch = if is_git {
        run_cmd("git", &["rev-parse", "--abbrev-ref", "HEAD"], cwd)
            .await
            .map(|s| s.trim().to_string())
    } else {
        None
    };

    let head_sha = if is_git {
        run_cmd("git", &["rev-parse", "--short", "HEAD"], cwd)
            .await
            .map(|s| s.trim().to_string())
    } else {
        None
    };

    let remote_url = if is_git {
        run_cmd("git", &["remote", "get-url", "origin"], cwd)
            .await
            .map(|s| s.trim().to_string())
    } else {
        None
    };

    let changes = if is_git {
        run_cmd("git", &["status", "--short"], cwd)
            .await
            .map(|raw| {
                raw.lines()
                    .filter(|l| l.len() >= 4)
                    .map(|l| GitFileChange {
                        status: l[0..2].trim().to_string(),
                        path: l[3..].trim().to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    } else {
        vec![]
    };

    let diff = if is_git {
        let unstaged = run_cmd("git", &["diff", "--no-color"], cwd)
            .await
            .unwrap_or_default();
        let staged = run_cmd("git", &["diff", "--cached", "--no-color"], cwd)
            .await
            .unwrap_or_default();
        let combined = if staged.is_empty() {
            unstaged
        } else if unstaged.is_empty() {
            staged
        } else {
            format!("{staged}\n{unstaged}")
        };
        if combined.len() > 24000 {
            format!("{}\n... (diff truncated)", &combined[..24000])
        } else {
            combined
        }
    } else {
        String::new()
    };

    let gh_available = run_cmd("gh", &["auth", "status"], cwd).await.is_some();
    let open_prs = if is_git && gh_available {
        run_cmd(
            "gh",
            &[
                "pr",
                "list",
                "--limit",
                "10",
                "--json",
                "number,title,state,headRefName,url,author",
            ],
            cwd,
        )
        .await
        .and_then(|raw| serde_json::from_str::<Vec<serde_json::Value>>(&raw).ok())
        .map(|items| {
            items
                .into_iter()
                .filter_map(|v| {
                    Some(PullRequestItem {
                        number: v.get("number")?.as_u64()?,
                        title: v.get("title")?.as_str()?.to_string(),
                        state: v.get("state")?.as_str().unwrap_or("OPEN").to_string(),
                        head_ref_name: v
                            .get("headRefName")
                            .and_then(|s| s.as_str())
                            .unwrap_or("")
                            .to_string(),
                        url: v.get("url")?.as_str()?.to_string(),
                        author: v
                            .get("author")
                            .and_then(|a| a.get("login"))
                            .and_then(|l| l.as_str())
                            .unwrap_or("unknown")
                            .to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
    } else {
        vec![]
    };

    let agents_md_path = Path::new(cwd).join("AGENTS.md");
    let agents_md = fs::read_to_string(&agents_md_path).unwrap_or_default();

    WorkspaceSnapshot {
        path: cwd.to_string(),
        name,
        is_git,
        branch,
        remote_url,
        head_sha,
        changes,
        diff,
        gh_available,
        open_prs,
        agents_md,
    }
}

pub fn write_agents_md(cwd: &str, content: &str) -> Result<(), String> {
    let path = Path::new(cwd).join("AGENTS.md");
    fs::write(&path, content).map_err(|e| format!("Failed writing AGENTS.md: {e}"))
}

pub async fn pick_folder_macos() -> Option<String> {
    let output = Command::new("osascript")
        .args([
            "-e",
            "POSIX path of (choose folder with prompt \"Choose a repository workspace for Tota\")",
        ])
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() {
        None
    } else {
        Some(path.trim_end_matches('/').to_string())
    }
}

pub async fn create_github_pr(cwd: &str, title: &str, body: &str, draft: bool) -> Result<String, String> {
    let mut args = vec!["pr", "create", "--title", title, "--body", body];
    if draft {
        args.push("--draft");
    }
    let output = Command::new("gh")
        .args(&args)
        .current_dir(cwd)
        .output()
        .await
        .map_err(|e| format!("Failed running gh pr create: {e}"))?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "gh pr create failed (ensure changes are committed & pushed on a branch)".to_string()
        } else {
            err
        });
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}
