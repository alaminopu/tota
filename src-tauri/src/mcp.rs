//! Integrations: a client for MCP servers such as Linear, Sentry or Grafana.
//!
//! Connections and tokens stay in this process. A task asks for a tool over
//! the same channel it uses for approvals, and only ever sees the result.

use crate::store::{Paths, load, save};
use crate::util::truncate;
use rmcp::model::{CallToolRequestParams, ClientCapabilities, ClientConfig, Implementation, ProtocolVersion};
use rmcp::service::RunningService;
use rmcp::transport::auth::{
    AuthClient, AuthError, AuthorizationManager, AuthorizationRequest, AuthorizationSession, CredentialStore, StoredCredentials,
};
use rmcp::transport::child_process::{TokioChildProcess, which_command};
use rmcp::transport::streamable_http_client::{StreamableHttpClientTransport, StreamableHttpClientTransportConfig};
use rmcp::{RoleClient, ServiceExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

const CONNECT: Duration = Duration::from_secs(45);
const CALL: Duration = Duration::from_secs(120);
const SIGN_IN: Duration = Duration::from_secs(300);
const MAX_RESULT: usize = 80_000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Server {
    pub id: String,
    pub name: String,
    /// Catalog entry it came from, or empty for one the user described.
    pub preset: String,
    /// Remote server. Empty when `command` is used instead.
    pub url: String,
    /// Local server, as typed: `npx -y some-mcp-server`.
    pub command: String,
    pub enabled: bool,
}

/// What must not reach the UI or a task.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Auth {
    pub token: String,
    pub env: BTreeMap<String, String>,
    oauth: Option<Value>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub read_only: bool,
    #[serde(skip)]
    schema: Value,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct State {
    /// off | connecting | connected | signin | error
    status: &'static str,
    error: Option<String>,
    tools: Vec<Tool>,
}

type Client = RunningService<RoleClient, ClientConfig>;
type Slot = Arc<tokio::sync::Mutex<Option<Arc<Client>>>>;
type Auths = Arc<Mutex<BTreeMap<String, Auth>>>;

pub struct Mcp {
    file: PathBuf,
    auth_file: PathBuf,
    servers: Mutex<Vec<Server>>,
    auth: Auths,
    states: Mutex<HashMap<String, State>>,
    slots: Mutex<HashMap<String, Slot>>,
    /// Dropping the sender gives up on a sign-in that is waiting for the browser.
    logins: Mutex<HashMap<String, oneshot::Sender<()>>>,
    changed: Box<dyn Fn(Value) + Send + Sync>,
}

struct Failure {
    signin: bool,
    text: String,
}

impl Failure {
    fn new(e: impl std::fmt::Display + std::fmt::Debug) -> Self {
        let debug = format!("{e:?}");
        let signin = ["AuthRequired", "AuthorizationRequired", "TokenRefreshRejected", "Auth required", "401 Unauthorized"].iter().any(|s| debug.contains(s));
        Failure { signin, text: truncate(&crate::engine::clean_error(&e.to_string()), 600) }
    }
    fn plain(text: impl Into<String>) -> Self {
        Failure { signin: false, text: text.into() }
    }
}

/// Whether it could be a server at all.
pub(crate) fn check(s: &Server) -> Result<(), String> {
    if s.name.is_empty() {
        return Err("Give the integration a name.".into());
    }
    if s.url.is_empty() == s.command.is_empty() {
        return Err("Enter either a web address or a command.".into());
    }
    if !s.url.is_empty() {
        let u = reqwest::Url::parse(&s.url).map_err(|_| "That is not a valid web address.")?;
        if u.scheme() != "https" && !(u.scheme() == "http" && is_local(&u)) {
            return Err("The address must start with https:// so your token stays private.".into());
        }
    } else if split_command(&s.command).map_or(true, |w| w.is_empty()) {
        return Err("That command has an unclosed quote.".into());
    }
    Ok(())
}

impl Mcp {
    pub fn new(paths: &Paths, changed: Box<dyn Fn(Value) + Send + Sync>) -> Self {
        let (file, auth_file) = (paths.home.join("mcp.json"), paths.home.join("mcp-secrets.json"));
        Mcp {
            servers: Mutex::new(load(&file).unwrap_or_default()),
            auth: Arc::new(Mutex::new(load(&auth_file).unwrap_or_default())),
            states: Default::default(),
            slots: Default::default(),
            logins: Default::default(),
            file,
            auth_file,
            changed,
        }
    }

    /// For the UI: servers with their state, never their secrets.
    pub fn list(&self) -> Value {
        // Copied first: `save` holds this lock while it takes the one for secrets.
        let servers = self.servers.lock().unwrap().clone();
        let states = self.states.lock().unwrap();
        let auth = self.auth.lock().unwrap();
        let all: Vec<Value> = servers.iter().map(|s| {
            let mut v = json!(s);
            let state = states.get(&s.id).cloned().unwrap_or(State { status: "off", ..Default::default() });
            for (k, x) in json!(state).as_object().unwrap() {
                v[k] = x.clone();
            }
            let a = auth.get(&s.id);
            v["hasToken"] = json!(a.is_some_and(|a| !a.token.is_empty()));
            v["envNames"] = json!(a.map(|a| a.env.keys().cloned().collect::<Vec<_>>()).unwrap_or_default());
            v
        }).collect();
        json!(all)
    }

    fn set_state(&self, id: &str, state: State) {
        self.states.lock().unwrap().insert(id.into(), state);
        (self.changed)(self.list());
    }

    pub fn servers(&self) -> Vec<Server> {
        self.servers.lock().unwrap().clone()
    }

    fn enabled(&self) -> Vec<Server> {
        self.servers.lock().unwrap().iter().filter(|s| s.enabled).cloned().collect()
    }

    pub fn names(&self) -> Vec<String> {
        self.enabled().into_iter().map(|s| s.name).collect()
    }

    fn get(&self, id: &str) -> Result<Server, String> {
        self.servers.lock().unwrap().iter().find(|s| s.id == id).cloned().ok_or_else(|| "That integration no longer exists.".into())
    }

    /// Add or change a server. `auth` replaces the saved secrets when given.
    pub async fn save(&self, mut s: Server, auth: Option<Auth>) -> Result<Server, String> {
        s.name = s.name.trim().into();
        s.url = s.url.trim().into();
        s.command = s.command.trim().into();
        check(&s)?;
        {
            let mut all = self.servers.lock().unwrap();
            if all.iter().any(|x| x.id != s.id && x.name.eq_ignore_ascii_case(&s.name)) {
                return Err(format!("You already have an integration named {}.", s.name));
            }
            let mut next = all.clone();
            match next.iter_mut().find(|x| x.id == s.id) {
                Some(old) => {
                    // A sign-in belongs to the address it was made for.
                    if old.url != s.url || old.command != s.command {
                        self.edit_auth(|a| a.remove(&s.id).map(drop).unwrap_or(()))?;
                    }
                    *old = s.clone();
                }
                None => {
                    s.id = format!("mcp-{}-{}", crate::util::now_ms(), next.len());
                    next.push(s.clone());
                }
            }
            save(&self.file, &next, true)?;
            *all = next;
        }
        if let Some(mut a) = auth {
            a.oauth = None;
            a.token = a.token.trim().into();
            self.edit_auth(|all| drop(all.insert(s.id.clone(), a)))?;
        }
        self.drop_client(&s.id).await;
        self.set_state(&s.id, State { status: "off", ..Default::default() });
        Ok(s)
    }

    pub fn preset(&self, preset: &str) -> Option<Server> {
        self.servers.lock().unwrap().iter().find(|s| s.preset == preset).cloned()
    }

    /// Add a known service with a token, or give the one that is there a new token.
    pub async fn use_token(&self, preset: &str, name: &str, url: &str, token: &str) -> Result<(), String> {
        let mut s = self.preset(preset).unwrap_or_else(|| Server { name: name.into(), preset: preset.into(), ..Default::default() });
        {
            // The user may have given a server of their own this name.
            let all = self.servers.lock().unwrap();
            let taken = |n: &str| all.iter().any(|x| x.id != s.id && x.name.eq_ignore_ascii_case(n));
            if taken(&s.name) {
                s.name = (1..).map(|i| if i == 1 { format!("{name} tools") } else { format!("{name} tools {i}") }).find(|n| !taken(n)).unwrap_or_default();
            }
        }
        (s.url, s.command, s.enabled) = (url.into(), String::new(), true);
        self.save(s, Some(Auth { token: token.into(), ..Default::default() })).await.map(|_| ())
    }

    pub async fn remove(&self, id: &str) -> Result<(), String> {
        self.cancel_login(id);
        self.drop_client(id).await;
        {
            let mut all = self.servers.lock().unwrap();
            let next: Vec<Server> = all.iter().filter(|s| s.id != id).cloned().collect();
            save(&self.file, &next, true)?;
            *all = next;
        }
        self.edit_auth(|a| drop(a.remove(id)))?;
        self.states.lock().unwrap().remove(id);
        self.slots.lock().unwrap().remove(id);
        (self.changed)(self.list());
        Ok(())
    }

    fn edit_auth(&self, f: impl FnOnce(&mut BTreeMap<String, Auth>)) -> Result<(), String> {
        edit_auth(&self.auth, &self.auth_file, f)
    }

    fn slot(&self, id: &str) -> Slot {
        self.slots.lock().unwrap().entry(id.into()).or_default().clone()
    }

    async fn drop_client(&self, id: &str) {
        let slot = self.slot(id);
        let old = slot.lock().await.take();
        // Closing also ends a local server's process.
        if let Some(c) = old {
            c.cancellation_token().cancel();
        }
    }

    /// The open connection, or a new one. One attempt at a time per server.
    async fn client(&self, s: &Server) -> Result<Arc<Client>, String> {
        let slot = self.slot(&s.id);
        let mut slot = slot.lock().await;
        if let Some(c) = slot.as_ref().filter(|c| !c.is_closed()) {
            return Ok(c.clone());
        }
        self.set_state(&s.id, State { status: "connecting", ..Default::default() });
        let opened = tokio::time::timeout(CONNECT, async {
            let c = self.open(s).await?;
            let tools = c.list_all_tools().await.map_err(Failure::new)?;
            Ok::<_, Failure>((c, tools))
        })
        .await
        .unwrap_or_else(|_| Err(Failure::plain("It did not answer in time.")));
        match opened {
            Ok((c, tools)) => {
                let tools = tools.into_iter().map(|t| Tool {
                    name: t.name.to_string(),
                    description: t.description.as_deref().unwrap_or("").to_string(),
                    read_only: t.annotations.as_ref().and_then(|a| a.read_only_hint).unwrap_or(false),
                    schema: Value::Object((*t.input_schema).clone()),
                }).collect();
                let c = Arc::new(c);
                *slot = Some(c.clone());
                self.set_state(&s.id, State { status: "connected", error: None, tools });
                Ok(c)
            }
            Err(f) => {
                let text = if f.signin { format!("{} needs you to sign in, in Settings under Integrations.", s.name) } else { f.text };
                self.set_state(&s.id, State { status: if f.signin { "signin" } else { "error" }, error: Some(text.clone()), ..Default::default() });
                Err(text)
            }
        }
    }

    async fn open(&self, s: &Server) -> Result<Client, Failure> {
        let me = ClientConfig::new(ClientCapabilities::default(), Implementation::new("Tota", env!("CARGO_PKG_VERSION")))
            // Newer versions are refused by some services, such as Stripe.
            .with_protocol_version(ProtocolVersion::V_2025_11_25);
        let auth = self.auth.lock().unwrap().get(&s.id).cloned().unwrap_or_default();
        if !s.command.is_empty() {
            let words = split_command(&s.command).map_err(Failure::new)?;
            let mut cmd = which_command(&words[0]).map_err(|_| Failure::plain(format!("{} was not found. Install it first.", words[0])))?;
            cmd.args(&words[1..]).envs(&auth.env).kill_on_drop(true);
            #[cfg(windows)]
            cmd.creation_flags(0x0800_0000);
            let (child, _) = TokioChildProcess::builder(cmd).stderr(Stdio::null()).spawn().map_err(Failure::new)?;
            return me.serve(child).await.map_err(Failure::new);
        }
        let config = StreamableHttpClientTransportConfig::with_uri(s.url.as_str());
        if !auth.token.is_empty() {
            let t = StreamableHttpClientTransport::from_config(config.auth_header(auth.token));
            return me.serve(t).await.map_err(Failure::new);
        }
        let mut manager = self.manager(s).await.map_err(Failure::new)?;
        // Offline or signed out, the server's own answer below is the better error.
        let _ = manager.initialize_from_store().await;
        let http = AuthClient::new(reqwest::Client::new(), manager);
        me.serve(StreamableHttpClientTransport::with_client(http, config)).await.map_err(Failure::new)
    }

    async fn manager(&self, s: &Server) -> Result<AuthorizationManager, AuthError> {
        let local = reqwest::Url::parse(&s.url).is_ok_and(|u| is_local(&u));
        let mut m = if local {
            AuthorizationManager::new_allowing_private_addresses(s.url.as_str()).await?
        } else {
            AuthorizationManager::new(s.url.as_str()).await?
        };
        m.set_credential_store(Store { id: s.id.clone(), auth: self.auth.clone(), file: self.auth_file.clone() });
        // Some known services show their sign-in page on another domain and
        // don't name themselves in the reply. Unknown ones must.
        m.set_allow_missing_response_issuer(!s.preset.is_empty());
        Ok(m)
    }

    /// Connect now, so that problems show on the page rather than in a task.
    pub async fn connect(&self, id: &str) -> Result<(), String> {
        let s = self.get(id)?;
        self.drop_client(id).await;
        self.client(&s).await.map(|_| ())
    }

    /// Open every enabled connection that is not open yet, side by side.
    pub async fn connect_all(self: &Arc<Self>) {
        let mut all = tokio::task::JoinSet::new();
        for s in self.enabled() {
            let me = self.clone();
            all.spawn(async move { me.client(&s).await.map(|_| ()) });
        }
        while all.join_next().await.is_some() {}
    }

    pub fn cancel_login(&self, id: &str) {
        self.logins.lock().unwrap().remove(id);
    }

    /// Sign in with the browser, then connect. `open` shows the page.
    pub async fn login(&self, id: &str, open: impl Fn(&str) -> Result<(), String>) -> Result<(), String> {
        // Registered first, so Cancel works before the browser opens too.
        let (stop, stopped) = oneshot::channel();
        self.logins.lock().unwrap().insert(id.into(), stop);
        tokio::select! {
            r = self.sign_in(id, open) => { self.cancel_login(id); r }
            _ = stopped => return Err("Sign-in was cancelled.".into()),
        }?;
        self.connect(id).await
    }

    async fn sign_in(&self, id: &str, open: impl Fn(&str) -> Result<(), String>) -> Result<(), String> {
        let s = self.get(id)?;
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.map_err(|e| format!("Could not wait for the browser: {e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let redirect = format!("http://127.0.0.1:{port}/callback");

        let say = |e: AuthError| match e {
            AuthError::NoAuthorizationSupport => format!("{} does not offer browser sign-in. Use an access token instead.", s.name),
            AuthError::RegistrationFailed(why) => format!("{} did not accept Tota as a new app, so it needs an access token instead. ({})", s.name, truncate(&why, 300)),
            e => format!("Sign-in failed: {}", truncate(&e.to_string(), 400)),
        };
        let mut manager = self.manager(&s).await.map_err(say)?;
        let found = manager.resolve_metadata().await.map_err(say)?;
        manager.set_metadata(found.metadata);
        let request = AuthorizationRequest::new(&redirect).with_client_name("Tota").with_initial_scope_selection();
        let session = AuthorizationSession::new(manager, request).await.map_err(|(_, e)| say(e))?;
        let page = session.get_authorization_url();
        if !page.starts_with("https://") && !reqwest::Url::parse(page).is_ok_and(|u| u.scheme() == "http" && is_local(&u)) {
            return Err("The service gave an unsafe sign-in address.".into());
        }

        open(page)?;
        let reply = tokio::time::timeout(SIGN_IN, wait_for_browser(listener, &redirect)).await.map_err(|_| "Sign-in timed out.")??;
        session.handle_callback_url(&reply).await.map_err(say)?;
        Ok(())
    }

    /// A task's request. `writes` says whether it may change anything.
    pub async fn request(&self, req: &Value, writes: bool) -> Value {
        let result = match req["op"].as_str() {
            Some("tools") => Ok(self.tools(req["server"].as_str().unwrap_or("")).await),
            Some("call") => self.call(req, writes).await,
            _ => Err("Unknown request.".into()),
        };
        match result {
            Ok(v) => v,
            Err(e) => json!({ "error": e }),
        }
    }

    async fn tools(&self, server: &str) -> Value {
        let mut out = vec![];
        for s in self.enabled().iter().filter(|s| server.is_empty() || s.name.eq_ignore_ascii_case(server)) {
            out.push(match self.client(s).await {
                Ok(_) => {
                    let tools = self.states.lock().unwrap().get(&s.id).map(|x| x.tools.clone()).unwrap_or_default();
                    let tools: Vec<Value> = tools.iter().map(|t| json!({ "name": t.name, "description": t.description, "readOnly": t.read_only, "input": t.schema })).collect();
                    json!({ "server": s.name, "tools": tools })
                }
                Err(e) => json!({ "server": s.name, "error": e, "tools": [] }),
            });
        }
        json!({ "servers": out })
    }

    async fn call(&self, req: &Value, writes: bool) -> Result<Value, String> {
        let (server, tool) = (req["server"].as_str().unwrap_or(""), req["tool"].as_str().unwrap_or(""));
        let s = self.enabled().into_iter().find(|s| s.name.eq_ignore_ascii_case(server)).ok_or_else(|| format!("No integration named {server}."))?;
        let client = self.client(&s).await?;
        let known = self.states.lock().unwrap().get(&s.id).and_then(|x| x.tools.iter().find(|t| t.name == tool).cloned());
        let known = known.ok_or_else(|| format!("{} has no tool named {tool}.", s.name))?;
        if !writes && !known.read_only {
            return Err("This is a read-only task, and that tool can make changes.".into());
        }
        let args = req["arguments"].as_object().cloned().unwrap_or_default();
        let r = tokio::time::timeout(CALL, client.call_tool(CallToolRequestParams::new(known.name).with_arguments(args)))
            .await
            .map_err(|_| format!("{} did not answer in time.", s.name))?;
        let r = match r {
            Ok(r) => json!(r),
            Err(e) => {
                let f = Failure::new(e);
                if f.signin {
                    self.drop_client(&s.id).await;
                    let error = Some(format!("{} needs you to sign in again.", s.name));
                    self.set_state(&s.id, State { status: "signin", error, ..Default::default() });
                }
                return Err(f.text);
            }
        };
        let mut parts: Vec<String> = r["content"].as_array().into_iter().flatten().map(|c| match c["type"].as_str() {
            Some("text") => c["text"].as_str().unwrap_or("").to_string(),
            Some("resource") => c["resource"]["text"].as_str().map_or_else(|| "[file]".into(), String::from),
            Some("resource_link") => c["uri"].as_str().unwrap_or("").to_string(),
            other => format!("[{}]", other.unwrap_or("content")),
        }).collect();
        if parts.iter().all(|p| p.is_empty()) && !r["structuredContent"].is_null() {
            parts = vec![r["structuredContent"].to_string()];
        }
        Ok(json!({ "text": truncate(&parts.join("\n"), MAX_RESULT), "failed": r["isError"] == true }))
    }
}

fn split_command(text: &str) -> Result<Vec<String>, shell_words::ParseError> {
    // On Windows a backslash is part of a path, not an escape.
    shell_words::split(&if cfg!(windows) { text.replace('\\', "\\\\") } else { text.to_string() })
}

fn is_local(u: &reqwest::Url) -> bool {
    matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}

fn edit_auth(auth: &Auths, file: &std::path::Path, f: impl FnOnce(&mut BTreeMap<String, Auth>)) -> Result<(), String> {
    let mut all = auth.lock().unwrap();
    let mut next = all.clone();
    f(&mut next);
    save(file, &next, true)?;
    *all = next;
    Ok(())
}

/// Wait for the sign-in page to send the browser back. Returns the full address.
async fn wait_for_browser(listener: TcpListener, redirect: &str) -> Result<String, String> {
    loop {
        let (mut socket, _) = listener.accept().await.map_err(|e| e.to_string())?;
        let mut line = String::new();
        // A browser may open a spare connection and say nothing on it.
        let read = BufReader::new(&mut socket);
        let mut read = tokio::io::AsyncReadExt::take(read, 16_384);
        let _ = tokio::time::timeout(Duration::from_secs(3), read.read_line(&mut line)).await;
        let path = line.strip_prefix("GET ").and_then(|l| l.split(' ').next()).unwrap_or("").to_string();
        let Some(query) = path.strip_prefix("/callback?") else {
            let _ = socket.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
            continue;
        };
        let url = format!("{redirect}?{query}");
        let failed = reqwest::Url::parse(&url).ok().and_then(|u| {
            let get = |k: &str| u.query_pairs().find(|(n, _)| n == k).map(|(_, v)| v.into_owned());
            get("error").map(|e| get("error_description").unwrap_or(e))
        });
        let text = if failed.is_some() { "Sign-in did not finish. Go back to Tota for details." } else { "You are signed in. You can close this tab and go back to Tota." };
        let body = format!("<!doctype html><meta charset=utf-8><title>Tota</title><body style=\"font:16px system-ui;padding:15vh 24px;text-align:center\">{text}");
        let head = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
        let _ = socket.write_all(format!("{head}{body}").as_bytes()).await;
        let _ = socket.shutdown().await;
        return match failed {
            Some(e) => Err(format!("Sign-in was refused: {}", truncate(&e, 300))),
            None => Ok(url),
        };
    }
}

/// Keeps a server's tokens in `mcp-secrets.json`.
struct Store {
    id: String,
    auth: Auths,
    file: PathBuf,
}

#[async_trait::async_trait]
impl CredentialStore for Store {
    async fn load(&self) -> Result<Option<StoredCredentials>, AuthError> {
        let v = self.auth.lock().unwrap().get(&self.id).and_then(|a| a.oauth.clone());
        Ok(v.and_then(|v| serde_json::from_value(v).ok()))
    }
    async fn save(&self, credentials: StoredCredentials) -> Result<(), AuthError> {
        let v = serde_json::to_value(credentials).map_err(|e| AuthError::CredentialStoreError(e.to_string()))?;
        edit_auth(&self.auth, &self.file, |all| all.entry(self.id.clone()).or_default().oauth = Some(v)).map_err(AuthError::CredentialStoreError)
    }
    async fn clear(&self) -> Result<(), AuthError> {
        edit_auth(&self.auth, &self.file, |all| {
            if let Some(a) = all.get_mut(&self.id) {
                a.oauth = None;
            }
        })
        .map_err(AuthError::CredentialStoreError)
    }
}
