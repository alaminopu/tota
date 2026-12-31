use serde::{Deserialize, Serialize};
use crate::util::{command, home_dir, pi_dist, run, write_atomic};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PiModelInfo {
    pub provider: String,
    pub model: String,
    pub context: String,
    pub thinking: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PiConfig {
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub default_provider: String,
    pub default_model: String,
    pub default_thinking_level: String,
    pub configured_providers: Vec<String>,
    pub models: Vec<PiModelInfo>,
    /// The model pi suggests for each provider that is ready to use.
    pub recommended: BTreeMap<String, String>,
    /// The model a task gets that has none of its own, as `provider/model`.
    pub usual: Option<String>,
    /// Models that can't be shown a picture, as `provider/model`.
    pub blind: Vec<String>,
    /// How each saved provider signs in: `api_key` or `oauth`.
    pub kinds: BTreeMap<String, String>,
    pub claude_code: crate::claude_code::Status,
    /// Installed from the package pi no longer updates.
    pub outdated: bool,
    pub settings_path: String,
    pub auth_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PiTestResult {
    pub ok: bool,
    pub message: String,
}

pub fn pi_agent_dir() -> PathBuf {
    std::env::var_os("PI_CODING_AGENT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".pi").join("agent"))
}

async fn resolve_pi_binary() -> (Option<String>, Option<String>) {
    let Ok(ver) = run("pi", &["--version"], &home_dir()).await else {
        return (None, None);
    };
    let finder = if cfg!(windows) { "where" } else { "which" };
    let path = run(finder, &["pi"], &home_dir()).await.unwrap_or_else(|_| "pi".into());
    (
        Some(path.lines().next().unwrap_or("pi").to_string()),
        Some(ver.trim().to_string()),
    )
}

/// Every model pi could use now.
async fn list_models() -> Vec<PiModelInfo> {
    let out = command("pi").arg("--list-models").args(crate::util::PI_ISOLATED).current_dir(home_dir()).stdin(Stdio::null()).output().await;
    let Some(out) = out.ok().filter(|o| o.status.success()) else { return vec![] };
    let text = String::from_utf8_lossy(&out.stdout);
    let rows = text.lines().skip(1).map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|c| c.len() >= 5);
    rows.map(|c| PiModelInfo { provider: c[0].into(), model: c[1].into(), context: c[2].into(), thinking: c[4] == "yes" }).collect()
}

/// Whether this `provider/model` can be used on this computer.
pub async fn can_use(model: &str) -> bool {
    match model.strip_prefix(crate::claude_code::PREFIX) {
        Some(m) => crate::claude_code::MODELS.contains(&m) && crate::claude_code::status().await.signed_in,
        None => list_models().await.iter().any(|m| format!("{}/{}", m.provider, m.model) == model),
    }
}

pub async fn get_pi_config() -> PiConfig {
    let dir = pi_agent_dir();
    let settings_path = dir.join("settings.json");
    let auth_path = dir.join("auth.json");

    let mut default_provider = String::new();
    let mut default_model = String::new();
    let mut default_thinking_level = "medium".to_string();

    if let Ok(raw) = fs::read_to_string(&settings_path)
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            default_provider = v
                .get("defaultProvider")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            default_model = v
                .get("defaultModel")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            default_thinking_level = v
                .get("defaultThinkingLevel")
                .and_then(|s| s.as_str())
                .unwrap_or("medium")
                .to_string();
        }

    let mut configured_providers = vec![];
    if let Ok(raw) = fs::read_to_string(&auth_path)
        && let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(&raw) {
            for (k, _) in map {
                configured_providers.push(k);
            }
            configured_providers.sort();
        }

    let ((binary_path, version), claude_code) = tokio::join!(resolve_pi_binary(), crate::claude_code::status());

    let models = if binary_path.is_some() { list_models().await } else { vec![] };

    let info: Info = match &binary_path {
        Some(_) => helper(&["info"]).await.unwrap_or_default(),
        None => Info::default(),
    };

    PiConfig {
        usual: if default_model.is_empty() { pick_model(&default_provider, &info.recommended) } else { Some(format!("{default_provider}/{default_model}")) },
        recommended: info.recommended,
        blind: info.blind,
        kinds: info.kinds,
        outdated: crate::util::pi_outdated().await,
        claude_code,
        binary_path,
        version,
        default_provider,
        default_model,
        default_thinking_level,
        configured_providers,
        models,
        settings_path: settings_path.display().to_string(),
        auth_path: auth_path.display().to_string(),
    }
}

/// The model to use when none is chosen in settings: `provider/model`.
pub async fn automatic_model() -> Option<String> {
    let settings = read_object(&pi_agent_dir().join("settings.json")).ok()?;
    let get = |k: &str| settings.get(k).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if !get("defaultModel").is_empty() {
        return None;
    }
    pick_model(&get("defaultProvider"), &helper(&["info"]).await?.recommended)
}

/// The preferred provider's suggestion, or that of the best one that is ready.
pub fn pick_model(provider: &str, recommended: &BTreeMap<String, String>) -> Option<String> {
    const ORDER: [&str; 5] = ["anthropic", "openai-codex", "openai", "google", "github-copilot"];
    let entry = std::iter::once(provider).chain(ORDER).find_map(|p| recommended.get_key_value(p)).or_else(|| recommended.iter().next());
    entry.map(|(p, m)| format!("{p}/{m}"))
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Info {
    recommended: BTreeMap<String, String>,
    blind: Vec<String>,
    kinds: BTreeMap<String, String>,
}

fn helper_command(args: &[&str]) -> Result<tokio::process::Command, String> {
    const SCRIPT: &str = include_str!("../resources/pi-helper.mjs");
    let dist = pi_dist().ok_or("This needs pi installed with npm.")?;
    let mut cmd = command("node");
    cmd.args(["--input-type=module", "-e", SCRIPT, "--"]).arg(dist).args(args).stdin(Stdio::null()).kill_on_drop(true);
    Ok(cmd)
}

async fn helper(args: &[&str]) -> Option<Info> {
    let out = tokio::time::timeout(Duration::from_secs(20), helper_command(args).ok()?.output()).await.ok()?.ok()?;
    serde_json::from_slice(&out.stdout).ok()
}

/// Plans whose owners let other apps sign in. Anthropic does not allow it for
/// Claude plans, so those are left out on purpose.
const PLANS: [&str; 2] = ["openai-codex", "github-copilot"];

/// Sign in to a plan with the browser. `show` gets the page and any code to type.
pub async fn sign_in(provider: &str, show: impl Fn(&str, &str)) -> Result<(), String> {
    if !PLANS.contains(&provider) {
        return Err("Signing in is not available for this provider. Use an API key.".into());
    }
    let mut child = helper_command(&["login", provider])?
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not run node: {e}"))?;
    let mut lines = BufReader::new(child.stdout.take().ok_or("No output")?).lines();
    let work = async {
        while let Ok(Some(line)) = lines.next_line().await {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
            if v["done"] == true {
                return Ok(());
            }
            if let Some(url) = v["url"].as_str().filter(|u| u.starts_with("https://")) {
                show(url, v["instructions"].as_str().unwrap_or(""));
            }
        }
        let out = child.wait_with_output().await.map_err(|e| e.to_string())?;
        let err = String::from_utf8_lossy(&out.stderr).to_string();
        let why = err.lines().find_map(|l| l.split_once("Error: ").map(|(_, m)| m.to_string()));
        Err(why.map_or("Sign-in did not finish.".into(), |w| format!("Sign-in failed: {w}")))
    };
    tokio::time::timeout(Duration::from_secs(600), work).await.unwrap_or_else(|_| Err("Sign-in timed out.".into()))
}

/// Forget a saved key or sign-in.
pub fn remove_provider(provider: &str) -> Result<(), String> {
    let path = pi_agent_dir().join("auth.json");
    let mut obj = read_object(&path)?;
    obj.remove(provider);
    let json = serde_json::to_string_pretty(&obj).map_err(|e| e.to_string())?;
    write_atomic(&path, &json, true)
}

/// Read a JSON object to edit. A file we can't parse is left alone.
fn read_object(path: &std::path::Path) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Err(e) => Err(format!("Could not read {}: {e}", path.display())),
        Ok(raw) if raw.trim().is_empty() => Ok(Default::default()),
        Ok(raw) => serde_json::from_str(&raw)
            .map_err(|e| format!("{} is not valid JSON ({e}), so it was left unchanged.", path.display())),
    }
}

pub fn save_pi_settings(
    provider: &str,
    model: &str,
    thinking_level: &str,
) -> Result<(), String> {
    let dir = pi_agent_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed creating ~/.pi/agent: {e}"))?;
    let path = dir.join("settings.json");

    let mut obj = read_object(&path)?;

    if !provider.trim().is_empty() {
        obj.insert(
            "defaultProvider".to_string(),
            serde_json::Value::String(provider.trim().to_string()),
        );
    }
    // Without a saved model, the recommended one is used.
    match model.trim() {
        "" => drop(obj.remove("defaultModel")),
        m => drop(obj.insert("defaultModel".into(), m.into())),
    }
    if !thinking_level.trim().is_empty() {
        obj.insert(
            "defaultThinkingLevel".to_string(),
            serde_json::Value::String(thinking_level.trim().to_string()),
        );
    }

    let json = serde_json::to_string_pretty(&serde_json::Value::Object(obj))
        .map_err(|e| format!("Failed serializing pi settings: {e}"))?;
    write_atomic(&path, &json, false)
}

pub fn save_pi_api_key(provider: &str, api_key: &str) -> Result<(), String> {
    let provider = provider.trim().to_lowercase();
    let key = api_key.trim();
    if provider.is_empty() || key.is_empty() {
        return Err("Provider and API key are required".to_string());
    }

    let dir = pi_agent_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed creating ~/.pi/agent: {e}"))?;
    let path = dir.join("auth.json");

    let mut obj = read_object(&path)?;

    obj.insert(
        provider,
        serde_json::json!({
            "type": "api_key",
            "key": key,
        }),
    );

    let json = serde_json::to_string_pretty(&serde_json::Value::Object(obj))
        .map_err(|e| format!("Failed serializing auth.json: {e}"))?;
    write_atomic(&path, &json, true)
}

pub async fn test_pi_connection(
    cwd: &str,
    provider: Option<&str>,
    model: Option<&str>,
    thinking_level: Option<&str>,
) -> PiTestResult {
    let (Some(bin), _) = resolve_pi_binary().await else {
        return PiTestResult {
            ok: false,
            message: "pi binary not found in PATH".to_string(),
        };
    };

    let mut cmd = command("pi");
    cmd.args(["--mode", "rpc", "--no-session", "--no-tools"]).args(crate::util::PI_ISOLATED);
    if let Some(p) = provider.filter(|s| !s.trim().is_empty()) {
        cmd.arg("--provider").arg(p.trim());
    }
    if let Some(m) = model.filter(|s| !s.trim().is_empty()) {
        cmd.arg("--model").arg(m.trim());
    }
    if let Some(t) = thinking_level.filter(|s| !s.trim().is_empty()) {
        cmd.arg("--thinking").arg(t.trim());
    }

    let Ok(mut child) = cmd
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
    else {
        return PiTestResult {
            ok: false,
            message: format!("Failed to spawn {bin}"),
        };
    };

    let Some(mut stdin) = child.stdin.take() else {
        return PiTestResult {
            ok: false,
            message: "Failed opening stdin".to_string(),
        };
    };
    let Some(stdout) = child.stdout.take() else {
        return PiTestResult {
            ok: false,
            message: "Failed opening stdout".to_string(),
        };
    };

    let prompt = serde_json::json!({
        "id": "ping-1",
        "type": "prompt",
        "message": "Reply with exactly: OK"
    });
    if stdin.write_all(format!("{prompt}\n").as_bytes()).await.is_err() {
        return PiTestResult {
            ok: false,
            message: "Failed writing prompt to pi".to_string(),
        };
    }
    let _ = stdin.flush().await;

    let read_fut = async {
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&line) {
                let kind = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if kind == "message_end" {
                    if let Some(m) = val.get("message")
                        && m.get("role").and_then(|r| r.as_str()) == Some("assistant") {
                            if m.get("stopReason").and_then(|s| s.as_str()) == Some("error") {
                                let raw = m
                                    .get("errorMessage")
                                    .and_then(|e| e.as_str())
                                    .unwrap_or("Unknown error");
                                let p = m.get("provider").and_then(|x| x.as_str()).unwrap_or("pi");
                                let mod_name = m.get("model").and_then(|x| x.as_str()).unwrap_or("");
                                return PiTestResult {
                                    ok: false,
                                    message: format!(
                                        "{p}/{mod_name}: {}",
                                        crate::engine::clean_error(raw)
                                    ),
                                };
                            }
                            return PiTestResult {
                                ok: true,
                                message: "Connected. The model replied.".to_string(),
                            };
                        }
                } else if kind == "response"
                    && val.get("success").and_then(|b| b.as_bool()) == Some(false)
                {
                    return PiTestResult {
                        ok: false,
                        message: val
                            .get("error")
                            .and_then(|e| e.as_str())
                            .unwrap_or("RPC error")
                            .to_string(),
                    };
                }
            }
        }
        PiTestResult {
            ok: false,
            message: "pi exited before responding".to_string(),
        }
    };

    let res = match tokio::time::timeout(Duration::from_secs(45), read_fut).await {
        Ok(r) => r,
        Err(_) => PiTestResult {
            ok: false,
            message: "Timed out waiting for pi response (45s)".to_string(),
        },
    };
    let _ = child.kill().await;
    res
}
