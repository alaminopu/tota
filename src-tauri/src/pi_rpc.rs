use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::Mutex;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessStatus {
    pub name: String,
    pub available: bool,
    pub binary_path: Option<String>,
    pub version: Option<String>,
    pub cwd: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessEvent {
    pub run_id: String,
    #[serde(rename = "type")]
    pub event_type: String,
    pub text: Option<String>,
    pub tool_name: Option<String>,
    pub timestamp: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartRunRequest {
    pub run_id: String,
    pub prompt: String,
    pub cwd: String,
    pub mode: String,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub thinking_level: Option<String>,
}

struct ActiveRun {
    child: Child,
    stdin: ChildStdin,
    cmd_seq: u64,
}

#[derive(Default)]
pub struct PiRpcManager {
    runs: Arc<Mutex<HashMap<String, ActiveRun>>>,
    resolved_bin: Arc<Mutex<Option<String>>>,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl PiRpcManager {
    pub async fn status(&self) -> HarnessStatus {
        let cwd = std::env::current_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| ".".to_string());

        let candidates = ["/opt/homebrew/bin/pi", "/usr/local/bin/pi", "pi"];
        for bin in candidates {
            if let Ok(output) = Command::new(bin).arg("--version").output().await {
                if output.status.success() {
                    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
                    *self.resolved_bin.lock().await = Some(bin.to_string());
                    return HarnessStatus {
                        name: "pi".to_string(),
                        available: true,
                        binary_path: Some(bin.to_string()),
                        version: Some(if version.is_empty() {
                            "installed".to_string()
                        } else {
                            version
                        }),
                        cwd,
                    };
                }
            }
        }

        HarnessStatus {
            name: "pi".to_string(),
            available: false,
            binary_path: None,
            version: None,
            cwd,
        }
    }

    pub async fn start_run(&self, app: AppHandle, req: StartRunRequest) -> Result<(), String> {
        let bin = {
            let guard = self.resolved_bin.lock().await;
            guard.clone()
        };
        let bin = match bin {
            Some(b) => b,
            None => {
                let st = self.status().await;
                st.binary_path.unwrap_or_else(|| "pi".to_string())
            }
        };

        self.stop_run(&req.run_id).await;

        let mut cmd = Command::new(&bin);
        cmd.arg("--mode").arg("rpc");
        if let Some(p) = req.provider.as_deref().filter(|s| !s.trim().is_empty()) {
            cmd.arg("--provider").arg(p.trim());
        }
        if let Some(m) = req.model.as_deref().filter(|s| !s.trim().is_empty()) {
            cmd.arg("--model").arg(m.trim());
        }
        if let Some(t) = req.thinking_level.as_deref().filter(|s| !s.trim().is_empty()) {
            cmd.arg("--thinking").arg(t.trim());
        }
        cmd.current_dir(&req.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed to spawn `{bin} --mode rpc`: {e}"))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Failed to open pi stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Failed to open pi stdout".to_string())?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| "Failed to open pi stderr".to_string())?;

        let run_id = req.run_id.clone();
        let _ = app.emit(
            "tota:harness-event",
            HarnessEvent {
                run_id: run_id.clone(),
                event_type: "started".to_string(),
                text: Some(format!("Started pi --mode rpc in {}", req.cwd)),
                tool_name: None,
                timestamp: now_ms(),
            },
        );

        // Stream stdout JSONL events
        let app_out = app.clone();
        let run_id_out = run_id.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                    if let Some(ev) = map_pi_json(&run_id_out, &val) {
                        let _ = app_out.emit("tota:harness-event", ev);
                    }
                } else {
                    let _ = app_out.emit(
                        "tota:harness-event",
                        HarnessEvent {
                            run_id: run_id_out.clone(),
                            event_type: "text_delta".to_string(),
                            text: Some(format!("{trimmed}\n")),
                            tool_name: None,
                            timestamp: now_ms(),
                        },
                    );
                }
            }
            let _ = app_out.emit(
                "tota:harness-event",
                HarnessEvent {
                    run_id: run_id_out,
                    event_type: "stopped".to_string(),
                    text: Some("pi session closed".to_string()),
                    tool_name: None,
                    timestamp: now_ms(),
                },
            );
        });

        // Stream stderr status lines
        let app_err = app.clone();
        let run_id_err = run_id.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    let _ = app_err.emit(
                        "tota:harness-event",
                        HarnessEvent {
                            run_id: run_id_err.clone(),
                            event_type: "status".to_string(),
                            text: Some(trimmed.to_string()),
                            tool_name: None,
                            timestamp: now_ms(),
                        },
                    );
                }
            }
        });

        let prefix = match req.mode.as_str() {
            "review" => "[Review Task] Audit carefully and list findings with file paths and line numbers: ",
            "ask" => "[Read-Only Investigation] Do not modify files; explain root cause and options: ",
            _ => "",
        };

        let mut active = ActiveRun {
            child,
            stdin,
            cmd_seq: 1,
        };

        let payload = serde_json::json!({
            "id": "cmd-1",
            "type": "prompt",
            "message": format!("{prefix}{}", req.prompt),
        });
        active
            .stdin
            .write_all(format!("{payload}\n").as_bytes())
            .await
            .map_err(|e| format!("Failed writing initial prompt to pi: {e}"))?;
        let _ = active.stdin.flush().await;

        self.runs.lock().await.insert(run_id, active);
        Ok(())
    }

    pub async fn send_followup(&self, run_id: &str, message: &str) -> Result<(), String> {
        let mut map = self.runs.lock().await;
        let run = map
            .get_mut(run_id)
            .ok_or_else(|| format!("No active pi session for run {run_id}"))?;
        run.cmd_seq += 1;
        let payload = serde_json::json!({
            "id": format!("cmd-{}", run.cmd_seq),
            "type": "prompt",
            "message": message,
        });
        run.stdin
            .write_all(format!("{payload}\n").as_bytes())
            .await
            .map_err(|e| format!("Failed sending followup to pi: {e}"))?;
        let _ = run.stdin.flush().await;
        Ok(())
    }

    pub async fn stop_run(&self, run_id: &str) {
        if let Some(mut run) = self.runs.lock().await.remove(run_id) {
            let _ = run.child.kill().await;
        }
    }

    pub async fn stop_all(&self) {
        let drained: Vec<ActiveRun> = {
            let mut map = self.runs.lock().await;
            map.drain().map(|(_, v)| v).collect()
        };
        for mut run in drained {
            let _ = run.child.kill().await;
        }
    }
}

fn map_pi_json(run_id: &str, msg: &serde_json::Value) -> Option<HarnessEvent> {
    let kind = msg.get("type").and_then(|v| v.as_str()).unwrap_or("");
    match kind {
        "message_update" => {
            let inner = msg.get("assistantMessageEvent")?;
            if inner.get("type").and_then(|v| v.as_str()) == Some("text_delta") {
                let delta = inner.get("delta").and_then(|v| v.as_str())?;
                return Some(HarnessEvent {
                    run_id: run_id.to_string(),
                    event_type: "text_delta".to_string(),
                    text: Some(delta.to_string()),
                    tool_name: None,
                    timestamp: now_ms(),
                });
            }
            None
        }
        "tool_execution_start" => {
            let tool_name = msg
                .get("toolName")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let summary = msg
                .get("args")
                .and_then(|a| {
                    a.get("path")
                        .or_else(|| a.get("command"))
                        .or_else(|| a.get("file_path"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                });
            Some(HarnessEvent {
                run_id: run_id.to_string(),
                event_type: "tool_start".to_string(),
                text: summary,
                tool_name,
                timestamp: now_ms(),
            })
        }
        "tool_execution_end" => Some(HarnessEvent {
            run_id: run_id.to_string(),
            event_type: "tool_end".to_string(),
            text: None,
            tool_name: msg
                .get("toolName")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            timestamp: now_ms(),
        }),
        "message_end" => {
            let m = msg.get("message")?;
            if m.get("role").and_then(|v| v.as_str()) != Some("assistant") {
                return None;
            }
            if m.get("stopReason").and_then(|v| v.as_str()) == Some("error") {
                let provider = m.get("provider").and_then(|v| v.as_str()).unwrap_or("pi");
                let model = m.get("model").and_then(|v| v.as_str()).unwrap_or("default");
                let raw_err = m
                    .get("errorMessage")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Assistant returned an error");
                let clean = extract_clean_error(raw_err);
                return Some(HarnessEvent {
                    run_id: run_id.to_string(),
                    event_type: "error".to_string(),
                    text: Some(format!("{provider} / {model}: {clean}")),
                    tool_name: None,
                    timestamp: now_ms(),
                });
            }
            None
        }
        "agent_end" | "turn_end" => Some(HarnessEvent {
            run_id: run_id.to_string(),
            event_type: "turn_end".to_string(),
            text: None,
            tool_name: None,
            timestamp: now_ms(),
        }),
        "response" if msg.get("success").and_then(|v| v.as_bool()) == Some(false) => {
            Some(HarnessEvent {
                run_id: run_id.to_string(),
                event_type: "error".to_string(),
                text: msg
                    .get("error")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
                tool_name: None,
                timestamp: now_ms(),
            })
        }
        _ => None,
    }
}

pub fn extract_clean_error(raw: &str) -> String {
    // Unwrap nested Google/OpenAI/Anthropic JSON error envelopes if present
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) {
        if let Some(inner_msg) = v.get("error").and_then(|e| e.get("message")).and_then(|m| m.as_str()) {
            if let Ok(inner_v) = serde_json::from_str::<serde_json::Value>(inner_msg) {
                if let Some(deep) = inner_v.get("error").and_then(|e| e.get("message")).and_then(|m| m.as_str()) {
                    return deep.to_string();
                }
            }
            return inner_msg.to_string();
        }
    }
    raw.to_string()
}
