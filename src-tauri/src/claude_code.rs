//! The user's own Claude Code as the agent, instead of pi.
//!
//! It is the program they installed, unchanged, with the sign-in they made in it. Tota
//! never offers that sign-in, and never reads or keeps it: it only asks whether there is one.

use crate::pi_config::PiTestResult;
use crate::util::{command, home_dir, pi_dist, write_atomic};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::process::Command;

/// Models are named `claude-code/<model>`, and `claude-code/` alone is its own choice.
pub const PREFIX: &str = "claude-code/";
/// The names it knows its models by. The window offers the same.
pub const MODELS: [&str; 4] = ["fable", "opus", "sonnet", "haiku"];
/// How the bridge's session files end.
pub const SESSION: &str = ".claude.json";
const BRIDGE: &str = include_str!("../resources/claude-bridge.mjs");

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub installed: bool,
    pub signed_in: bool,
    /// It gave no answer, so nothing is known.
    pub unknown: bool,
    /// The kind of Claude plan. Without one, use is billed by Anthropic.
    pub plan: Option<String>,
}

/// The program itself. On Windows npm puts a `.cmd` in front, which can't be started directly.
fn find() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) {
        &["claude.exe", "node_modules/@anthropic-ai/claude-code/bin/claude.exe", "node_modules/@anthropic-ai/claude-code/cli.js"]
    } else {
        &["claude"]
    };
    std::env::split_paths(&std::env::var_os("PATH")?).flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())
}

/// A key or another account in the environment would be used, and billed, instead of the
/// sign-in the user sees in Claude Code. The others are set when Tota was started from inside it.
fn own_sign_in_only(cmd: &mut Command) {
    for (k, _) in std::env::vars_os() {
        let name = k.to_string_lossy();
        if ["ANTHROPIC_", "CLAUDE_CODE_USE_"].iter().any(|p| name.starts_with(p))
            || ["CLAUDE_CODE_OAUTH_TOKEN", "AWS_BEARER_TOKEN_BEDROCK", "CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_CODE_SSE_PORT", "CLAUDE_CODE_SESSION_ID"].contains(&name.as_ref())
        {
            cmd.env_remove(&k);
        }
    }
}

fn claude(args: &[&str]) -> Option<Command> {
    let path = find()?;
    let mut cmd = if path.extension().is_some_and(|e| e == "js") {
        let mut node = command("node");
        node.arg(path);
        node
    } else {
        command(&path.display().to_string())
    };
    own_sign_in_only(&mut cmd);
    cmd.args(args).current_dir(home_dir()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    Some(cmd)
}

/// What the last look said, for when there is no time to look.
static PLAN: AtomicBool = AtomicBool::new(false);
pub fn on_plan() -> bool {
    PLAN.load(Ordering::Relaxed)
}

pub async fn status() -> Status {
    let Some(mut cmd) = claude(&["auth", "status"]) else { return Status::default() };
    let out = tokio::time::timeout(Duration::from_secs(20), cmd.output()).await;
    let v = out.ok().and_then(Result::ok).and_then(|o| serde_json::from_slice(&o.stdout).ok()).unwrap_or(Value::Null);
    let now = read_status(&v);
    if !now.unknown {
        PLAN.store(now.signed_in && now.plan.is_some(), Ordering::Relaxed);
    }
    now
}

fn not_ready(now: &Status) -> Option<&'static str> {
    if now.unknown {
        Some("Claude Code did not say whether you are signed in. Try again, or run `claude update` in a terminal.")
    } else if !now.signed_in {
        Some("Claude Code is not signed in. Run `claude` in a terminal and sign in there, then try again.")
    } else {
        None
    }
}

/// It also says who is signed in. That stays out of Tota.
fn read_status(v: &Value) -> Status {
    let plan = (v["authMethod"] == "claude.ai").then(|| v["subscriptionType"].as_str().unwrap_or("").to_string());
    Status { installed: true, signed_in: v["loggedIn"] == true, unknown: !v["loggedIn"].is_boolean(), plan }
}

/// Everything a task needs to run with Claude Code.
pub struct Job<'a> {
    pub worker: &'a Path,
    pub id: &'a str,
    pub root: &'a Path,
    pub extension: &'a Path,
    pub sessions: &'a Path,
    pub session: Option<&'a str>,
    pub tools: &'a str,
    pub prompt: String,
    /// Give it the project's AGENTS.md or CLAUDE.md.
    pub context: bool,
    pub model: &'a str,
    pub effort: &'a str,
    /// What may still be spent today. None: no limit.
    pub budget: Option<f64>,
}

pub fn folder(worker: &Path, id: &str) -> PathBuf {
    worker.join(format!("{id}.claude"))
}

pub async fn worker(job: Job<'_>) -> Result<Command, String> {
    let path = find().ok_or("Claude Code is not installed. Install it, or choose another provider in Settings → Agent.")?;
    let now = status().await;
    if let Some(why) = not_ready(&now) {
        return Err(why.into());
    }
    if now.plan.is_none() && job.budget.is_some_and(|b| b <= 0.0) {
        return Err("Today's spending limit is used up. Raise it in Settings → Limits.".into());
    }
    let dist = pi_dist().ok_or("Tota's tools need pi installed with npm. Open Settings → Agent for the install command.")?;
    let bridge = job.worker.join("claude-bridge.mjs");
    write_atomic(&bridge, BRIDGE, true)?;
    let folder = folder(job.worker, job.id);
    let file = folder.join("job.json");
    let v = json!({
        "dist": dist,
        "extension": job.extension,
        "root": job.root,
        "tools": job.tools.split(',').collect::<Vec<_>>(),
        "prompt": job.prompt,
        "context": job.context,
        "sessions": job.sessions,
        "session": job.session,
        "model": job.model,
        "effort": job.effort,
        "claude": path,
        "folder": folder,
        "plan": now.plan.is_some(),
        "budget": job.budget,
    });
    write_atomic(&file, &v.to_string(), true)?;
    let mut cmd = command("node");
    own_sign_in_only(&mut cmd);
    cmd.arg(bridge).arg(file);
    Ok(cmd)
}

/// One short question, to see that it answers.
pub async fn test(model: &str) -> PiTestResult {
    let result = |ok, message: &str| PiTestResult { ok, message: message.into() };
    let now = status().await;
    if !now.installed {
        return result(false, "Claude Code is not installed.");
    }
    if let Some(why) = not_ready(&now) {
        return result(false, why);
    }
    let mut args = vec!["-p", "Reply with exactly: OK", "--output-format", "json", "--restricted", "--tools", "", "--strict-mcp-config", "--disable-slash-commands", "--no-chrome", "--no-session-persistence"];
    if !model.is_empty() {
        args.extend(["--model", model]);
    }
    let Some(mut cmd) = claude(&args) else { return result(false, "Claude Code is not installed.") };
    match tokio::time::timeout(Duration::from_secs(90), cmd.output()).await {
        Err(_) => result(false, "Claude Code did not answer in time."),
        Ok(Err(e)) => result(false, &format!("Claude Code could not be started: {e}")),
        Ok(Ok(out)) => match serde_json::from_slice::<Value>(&out.stdout) {
            Ok(v) if v["is_error"] == false => result(true, "Connected. The model replied."),
            Ok(v) if v["result"].is_string() => result(false, &crate::engine::clean_error(v["result"].as_str().unwrap_or(""))),
            _ => {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                result(false, if err.contains("unknown option") { "This version of Claude Code is too old for Tota. Run `claude update` in a terminal." } else if err.is_empty() { "Claude Code gave no answer." } else { &err })
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plan_is_free_of_charges() {
        let read = |v| read_status(&v);
        let plan = read(json!({ "loggedIn": true, "authMethod": "claude.ai", "subscriptionType": "max", "email": "someone@example.com" }));
        assert_eq!(plan, Status { installed: true, signed_in: true, unknown: false, plan: Some("max".into()) });
        assert_eq!(read(json!({ "loggedIn": true, "authMethod": "console" })).plan, None);
        let out = read(json!({ "loggedIn": false, "authMethod": "none" }));
        assert!(!out.signed_in && !out.unknown);
        // No answer is not the same as being signed out.
        let none = read(Value::Null);
        assert!(!none.signed_in && none.unknown && not_ready(&none) != not_ready(&out));
    }
}
