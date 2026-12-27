use serde::{Deserialize, Serialize};
use crate::util::{home_dir, run, write_atomic};
use std::fs;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PiModelInfo {
    pub provider: String,
    pub model: String,
    pub context: String,
    pub thinking: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PiConfig {
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub default_provider: String,
    pub default_model: String,
    pub default_thinking_level: String,
    pub configured_providers: Vec<String>,
    pub models: Vec<PiModelInfo>,
    pub settings_path: String,
    pub auth_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PiTestResult {
    pub ok: bool,
    pub message: String,
}

fn pi_agent_dir() -> PathBuf {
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

    let (binary_path, version) = resolve_pi_binary().await;

    let mut models = vec![];
    if let Some(bin) = binary_path.as_deref()
        && let Ok(out) = Command::new(bin).arg("--list-models").stdin(Stdio::null()).output().await
            && out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                for line in text.lines().skip(1) {
                    let cols: Vec<&str> = line.split_whitespace().collect();
                    if cols.len() >= 5 {
                        models.push(PiModelInfo {
                            provider: cols[0].to_string(),
                            model: cols[1].to_string(),
                            context: cols[2].to_string(),
                            thinking: cols[4] == "yes",
                        });
                    }
                }
            }

    PiConfig {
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
    if !model.trim().is_empty() {
        obj.insert(
            "defaultModel".to_string(),
            serde_json::Value::String(model.trim().to_string()),
        );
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

    let mut cmd = Command::new(&bin);
    cmd.args(["--mode", "rpc", "--no-session", "--no-tools"]);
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
