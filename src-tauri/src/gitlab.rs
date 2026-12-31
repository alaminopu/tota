//! GitLab, on gitlab.com or a server of its own: merge requests in the place of
//! GitHub's pull requests, and new issues.
//!
//! `integrations.rs` and `pr.rs` ask here first when an address or a project's
//! remote belongs to the connected GitLab.

use std::path::Path;
use std::time::Duration;

use reqwest::{Method, multipart::{Form, Part}};
use serde_json::{Value, json};

use crate::engine::Engine;
use crate::git::FileChange;
use crate::integrations::{Checks, Comments, MyPr, Pr, Talk, client, emulated, net_error, text};
use crate::pr::{LineComment, PrView, ReviewPost};
use crate::store::{GitlabLogin, PullRequest};
use crate::util::{now_ms, run, truncate};

const REJECTED: &str = "GitLab did not accept the token. It may have expired. Create a new one and connect again.";
const MR: &str = "/-/merge_requests/";

/// A project on the connected GitLab.
#[derive(Debug, Clone)]
pub struct Repo {
    login: GitlabLogin,
    /// `group/sub/app`
    pub path: String,
}

/// A merge request there.
pub struct Request {
    repo: Repo,
    iid: u64,
}

pub fn connected(e: &Engine) -> bool {
    !e.secrets().gitlab.token.is_empty()
}

pub fn is_mr(url: &str) -> bool {
    url.contains(MR)
}

/// The project in this folder, if its `origin` is on the connected GitLab.
pub async fn here(e: &Engine, cwd: &Path) -> Option<Repo> {
    let login = Some(e.secrets().gitlab).filter(|l| !l.token.is_empty())?;
    let remote = run("git", &["remote", "get-url", "origin"], cwd).await.ok()?;
    let path = path_in(&remote, &login.host)?;
    Some(Repo { login, path })
}

/// The merge request behind an address. Nothing if the address is not one, such as GitHub's.
pub fn at(e: &Engine, url: &str) -> Result<Option<Request>, String> {
    let Some((project, rest)) = url.split_once(MR) else { return Ok(None) };
    let login = e.secrets().gitlab;
    if login.token.is_empty() {
        return Err("GitLab is not connected. Connect it in Settings under Integrations.".into());
    }
    let path = project.strip_prefix("https://").and_then(|p| p.strip_prefix(login.host.as_str())).and_then(|p| p.strip_prefix('/'));
    let path = path.filter(|p| is_path(p)).ok_or("That merge request is on another GitLab than the connected one.")?.to_string();
    let iid = rest.split(['/', '?', '#']).next().and_then(|n| n.parse().ok()).ok_or("That is not a merge request.")?;
    Ok(Some(Request { repo: Repo { login, path }, iid }))
}

fn is_path(p: &str) -> bool {
    let plain = |s: &str| !s.is_empty() && !s.starts_with(['.', '-']) && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    p.contains('/') && p.split('/').all(plain)
}

/// `group/app` from a remote's address, if it is on this host.
fn path_in(remote: &str, host: &str) -> Option<String> {
    let remote = remote.trim();
    let (scheme, rest) = remote.split_once("://").map_or(("", remote), |(s, r)| (s, r));
    let end = rest.find('/').unwrap_or(rest.len());
    let rest = rest[..end].rfind('@').map_or(rest, |i| &rest[i + 1..]);
    let (at, path) = if scheme.is_empty() { rest.split_once(':')? } else { rest.split_once('/')? };
    let name = |h: &str| h.split(':').next().unwrap_or("").to_lowercase();
    let at = name(at);
    // GitLab's own way around a blocked ssh port.
    let at = at.strip_prefix("altssh.").unwrap_or(&at);
    let path = path.trim_matches('/').trim_end_matches(".git").to_string();
    (at == name(host) && is_path(&path)).then_some(path)
}

// ---- connecting ----------------------------------------------------------

/// Try a token before it is saved. `raw` is the address of a GitLab, or empty for gitlab.com.
pub async fn check(raw: &str, token: &str) -> Result<GitlabLogin, String> {
    let mut login = GitlabLogin { host: host(raw, "gitlab.com", "GitLab")?, token: token.trim().into(), user: String::new() };
    if login.token.is_empty() {
        return Err("Enter an access token.".into());
    }
    let user = call(&login, Method::GET, "user", None).await?;
    login.user = text(&user["username"]);
    if login.user.is_empty() {
        return Err("There is no GitLab at that address.".into());
    }
    // Not every kind of token can be asked about itself.
    if let Ok(t) = call(&login, Method::GET, "personal_access_tokens/self", None).await
        && t["scopes"].as_array().is_some_and(|s| !s.contains(&json!("api")))
    {
        return Err("This token is missing the `api` scope. Create one that has it.".into());
    }
    Ok(login)
}

/// The host of an address someone typed, or `usual` if they left it empty.
pub(crate) fn host(raw: &str, usual: &str, service: &str) -> Result<String, String> {
    let raw = raw.trim();
    if raw.starts_with("http://") {
        return Err("Tota only connects over https.".into());
    }
    let host = raw.trim_start_matches("https://").split(['/', '?', '#']).next().unwrap_or("").to_lowercase();
    if host.is_empty() || host.strip_prefix("www.") == Some(usual) {
        return Ok(usual.into());
    }
    let (name, port) = host.split_once(':').unwrap_or((&host, "443"));
    let ok = name.contains('.') && !name.starts_with(['.', '-']) && name.chars().all(|c| c.is_ascii_alphanumeric() || "-.".contains(c));
    if !ok || port.parse::<u16>().is_err() {
        return Err(format!("Enter the address of your {service}, such as {usual}."));
    }
    Ok(host)
}

// ---- asking --------------------------------------------------------------

fn base(l: &GitlabLogin) -> String {
    emulated().map_or_else(|| format!("https://{}", l.host), |b| format!("{b}/gitlab"))
}

async fn send(l: &GitlabLogin, method: Method, path: &str, body: Option<Value>) -> Result<reqwest::Response, String> {
    let mut req = client().request(method, format!("{}/api/{path}", base(l)));
    if let Some(b) = &body {
        req = req.json(b);
    }
    ask(l, req).await
}

async fn ask(l: &GitlabLogin, req: reqwest::RequestBuilder) -> Result<reqwest::Response, String> {
    let res = req.bearer_auth(&l.token).send().await.map_err(|e| net_error("GitLab", e))?;
    let code = res.status().as_u16();
    if (200..300).contains(&code) {
        return Ok(res);
    }
    let v: Value = res.json().await.unwrap_or(Value::Null);
    let why = said(&v["message"]).or(said(&v["error"]));
    Err(match (code, why) {
        (401, _) => REJECTED.into(),
        (403, _) => "Your GitLab account or token is not allowed to do that.".into(),
        (404, _) => "GitLab could not find it. It may be deleted, or your account can’t see it.".into(),
        (429, _) => "GitLab is rate limiting requests. Tota will try again shortly.".into(),
        (_, Some(why)) => format!("GitLab: {why}"),
        _ => format!("GitLab answered with an error ({code})."),
    })
}

/// GitLab explains itself in a text, a list, or a list for each field.
fn said(v: &Value) -> Option<String> {
    let s = match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().filter_map(said).collect::<Vec<_>>().join(" "),
        Value::Object(o) => o.iter().filter_map(|(k, v)| said(v).map(|v| format!("{k} {v}"))).collect::<Vec<_>>().join(" "),
        _ => String::new(),
    };
    Some(s).filter(|s| !s.is_empty())
}

async fn call(l: &GitlabLogin, method: Method, path: &str, body: Option<Value>) -> Result<Value, String> {
    let raw = send(l, method, &format!("v4/{path}"), body).await?.text().await.map_err(|e| net_error("GitLab", e))?;
    if raw.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&raw).map_err(|_| "GitLab's answer could not be read.".into())
}

impl Repo {
    fn api(&self, rest: &str) -> String {
        format!("projects/{}/{rest}", encode(&self.path))
    }

    async fn graphql(&self, query: &str) -> Result<Value, String> {
        let vars = json!({ "path": self.path, "me": self.login.user });
        let raw = send(&self.login, Method::POST, "graphql", Some(json!({ "query": query, "variables": vars }))).await?;
        let v: Value = raw.json().await.map_err(|_| "GitLab's answer could not be read.")?;
        if let Some(why) = v["errors"][0]["message"].as_str() {
            return Err(format!("GitLab: {why}"));
        }
        let project = v["data"]["project"].clone();
        if project.is_null() { Err(format!("GitLab can't find {}, or your account can't see it.", self.path)) } else { Ok(project) }
    }

    /// Open merge requests, for the inbox and routines.
    pub async fn open(&self) -> Result<Vec<Pr>, String> {
        let q = format!("query($path: ID!) {{ project(fullPath: $path) {{ all: mergeRequests(state: opened, first: 30, sort: UPDATED_DESC) {{ nodes {{ {ABOUT} }} }} }} }}");
        Ok(nodes(&self.graphql(&q).await?["all"]).iter().map(|m| pr(self, m)).collect())
    }

    /// Every open one, a page at a time.
    pub async fn all_open(&self) -> Result<Vec<Pr>, String> {
        let (mut all, mut after) = (vec![], String::new());
        for _ in 0..10 {
            let q = format!("query($path: ID!) {{ project(fullPath: $path) {{ all: mergeRequests(state: opened, first: 100, sort: UPDATED_DESC{after}) {{ nodes {{ {ABOUT} }} pageInfo {{ hasNextPage endCursor }} }} }} }}");
            let page = self.graphql(&q).await?["all"].clone();
            all.extend(nodes(&page).iter().map(|m| pr(self, m)));
            let next = page["pageInfo"]["endCursor"].as_str().filter(|_| page["pageInfo"]["hasNextPage"] == true);
            let Some(next) = next else { break };
            after = format!(", after: {}", json!(next));
        }
        // GitLab has no teams, so everyone else in the project is one.
        all.iter_mut().for_each(|p| p.team = !p.author.eq_ignore_ascii_case(&self.login.user));
        Ok(all)
    }

    /// Those that wait for the user's review, and the user's own.
    pub async fn mine(&self) -> Result<Vec<MyPr>, String> {
        let q = format!(
            "query($path: ID!, $me: String!) {{ project(fullPath: $path) {{
              asked: mergeRequests(state: opened, reviewerUsername: $me, draft: false, first: 20, sort: UPDATED_DESC) {{ nodes {{ {ABOUT} {STATE} }} }}
              own: mergeRequests(state: opened, authorUsername: $me, first: 20, sort: UPDATED_DESC) {{ nodes {{ {ABOUT} {STATE} {TALK} }} }}
            }} }}"
        );
        let v = self.graphql(&q).await?;
        let me = self.login.user.as_str();
        // Someone who gave a review stays on the list, until they are asked again.
        let waits = |m: &Value| {
            nodes(&m["reviewers"]).iter().any(|r| r["username"] == me && matches!(r["mergeRequestInteraction"]["reviewState"].as_str(), None | Some("UNREVIEWED" | "REVIEW_STARTED")))
        };
        let (asked, own) = (nodes(&v["asked"]), nodes(&v["own"]));
        let asked = asked.iter().filter(|m| m["author"]["username"] != me && waits(m)).map(|m| self.my_pr(m, true));
        Ok(asked.chain(own.iter().map(|m| self.my_pr(m, false))).collect())
    }

    fn my_pr(&self, m: &Value, to_review: bool) -> MyPr {
        MyPr {
            pr: pr(self, m),
            to_review,
            body: text(&m["description"]),
            head: text(&m["diffHeadSha"]),
            review: review(m["detailedMergeStatus"].as_str(), !nodes(&m["approvedBy"]).is_empty()),
            additions: m["diffStatsSummary"]["additions"].as_u64().unwrap_or(0),
            deletions: m["diffStatsSummary"]["deletions"].as_u64().unwrap_or(0),
            fork: m["sourceProjectId"] != m["targetProjectId"],
            via_team: false,
            comments: if to_review { Comments::default() } else { waiting(m, &self.login.user) },
        }
    }

    pub async fn create(&self, title: &str, body: &str, base: &str, branch: &str, draft: bool) -> Result<String, String> {
        let title = if draft { format!("Draft: {title}") } else { title.to_string() };
        let mr = json!({ "title": title, "description": body, "target_branch": base, "source_branch": branch });
        Ok(self.url(&call(&self.login, Method::POST, &self.api("merge_requests"), Some(mr)).await?))
    }

    /// Add a picture to the project's uploads. Gives the address to show it by in a description there.
    pub async fn upload(&self, png: Vec<u8>) -> Result<String, String> {
        let part = Part::bytes(png).file_name("picture.png").mime_str("image/png").map_err(|e| e.to_string())?;
        let req = client().post(format!("{}/api/v4/{}", base(&self.login), self.api("uploads"))).multipart(Form::new().part("file", part));
        let v: Value = ask(&self.login, req).await?.json().await.map_err(|_| "GitLab's answer could not be read.")?;
        Some(text(&v["url"])).filter(|u| !u.is_empty()).ok_or("GitLab did not say where the picture is.".into())
    }

    pub async fn issue(&self, title: &str, body: &str) -> Result<String, String> {
        let v = call(&self.login, Method::POST, &self.api("issues"), Some(json!({ "title": title, "description": body }))).await?;
        Ok(text(&v["web_url"]))
    }

    fn url(&self, mr: &Value) -> String {
        format!("https://{}/{}{MR}{}", self.login.host, self.path, mr["iid"].as_u64().unwrap_or(0))
    }

    pub fn request(&self, iid: u64) -> Request {
        Request { repo: self.clone(), iid }
    }

    pub fn user(&self) -> &str {
        &self.login.user
    }
}

pub fn account(e: &Engine) -> String {
    e.secrets().gitlab.user
}

const ABOUT: &str = "iid title description draft updatedAt sourceBranch diffHeadSha author { username } headPipeline { status } diffStatsSummary { additions deletions } sourceProjectId targetProjectId";
const STATE: &str = "detailedMergeStatus approvedBy(first: 1) { nodes { username } } reviewers { nodes { username mergeRequestInteraction { reviewState } } }";
const TALK: &str = "discussions(first: 60) { nodes { id resolvable resolved notes(first: 30) { nodes { id body createdAt system author { username bot } maxAccessLevelOfAuthor position { filePath newLine oldLine } } } } }";

fn nodes(v: &Value) -> Vec<Value> {
    v["nodes"].as_array().cloned().unwrap_or_default()
}

fn pr(repo: &Repo, m: &Value) -> Pr {
    // GraphQL writes this number as text.
    let number = m["iid"].as_str().and_then(|n| n.parse().ok()).unwrap_or(0);
    Pr {
        number,
        title: text(&m["title"]),
        branch: text(&m["sourceBranch"]),
        url: repo.url(&json!({ "iid": number })),
        author: text(&m["author"]["username"]),
        is_draft: m["draft"] == true,
        checks: checks(m["headPipeline"]["status"].as_str()),
        updated_at: text(&m["updatedAt"]),
        team: false,
    }
}

/// A pipeline's status, in the words used for GitHub's checks.
fn checks(status: Option<&str>) -> String {
    match status.unwrap_or("").to_lowercase().as_str() {
        "" | "skipped" => "none",
        "success" => "pass",
        "failed" | "canceled" => "fail",
        _ => "pending",
    }
    .into()
}

fn review(merge_status: Option<&str>, approved: bool) -> String {
    match merge_status.unwrap_or("").to_lowercase().as_str() {
        "requested_changes" => "CHANGES_REQUESTED",
        "not_approved" => "REVIEW_REQUIRED",
        _ if approved => "APPROVED",
        _ => "",
    }
    .into()
}

/// Open threads whose last word is not the user's. Without a name in `me`, everyone's, also the user's own.
fn waiting(m: &Value, me: &str) -> Comments {
    // Anyone can comment on a public project. Only people who may change it, and GitLab's own reviewer, are listened to.
    let known = |n: &Value| {
        me.is_empty() || matches!(n["maxAccessLevelOfAuthor"].as_str(), Some("Developer" | "Maintainer" | "Owner")) || (n["author"]["bot"] == true && n["author"]["username"] == "GitLabDuo")
    };
    let mine = |n: &Value| n["author"]["username"] == me && !me.is_empty();
    let mut out = Comments::default();
    let mut parts = vec![];
    for d in nodes(&m["discussions"]).iter().filter(|d| d["resolvable"] == true && d["resolved"] != true) {
        let notes: Vec<Value> = nodes(&d["notes"]).into_iter().filter(|n| n["system"] != true && (known(n) || mine(n))).collect();
        let Some(last) = notes.last().filter(|_| !notes.iter().all(mine)) else { continue };
        let answered = mine(last);
        let at = &notes[0]["position"];
        let place = match (at["filePath"].as_str(), at["newLine"].as_u64(), at["oldLine"].as_u64()) {
            (Some(p), Some(l), _) => format!("{p}:{l}"),
            (Some(p), None, Some(l)) => format!("{p} (line {l} before the change)"),
            (Some(p), None, None) => p.to_string(),
            _ => "About the whole change".into(),
        };
        let talk: Vec<String> = notes.iter().map(|n| format!("{}: {}", text(&n["author"]["username"]), truncate(text(&n["body"]).trim(), 3000))).collect();
        let said = talk.join("\n\n");
        if !answered {
            out.at = text(&last["createdAt"]).max(std::mem::take(&mut out.at));
            out.ids.push(text(&last["id"]));
            parts.push(format!("## {place}\n{said}"));
        }
        // `gid://gitlab/Discussion/<id>`, of which the rest of its interface knows the end.
        let id = text(&d["id"]).rsplit('/').next().unwrap_or_default().to_string();
        out.talks.push(Talk { id, last: text(&last["id"]), at: crate::desk::iso_time(&text(&last["createdAt"])), place, text: said, answered, by: text(&notes[0]["author"]["username"]), file: text(&at["filePath"]), line: at["newLine"].as_u64().map(|l| l as u32), url: format!("#note_{}", text(&notes[0]["id"]).rsplit('/').next().unwrap_or_default()), ..Default::default() });
    }
    out.open = parts.len() as u32;
    out.text = parts.join("\n\n");
    out
}

// ---- one merge request ---------------------------------------------------

impl Request {
    fn api(&self, rest: &str) -> String {
        self.repo.api(&format!("merge_requests/{}{rest}", self.iid))
    }

    async fn ask(&self, method: Method, rest: &str, body: Option<Value>) -> Result<Value, String> {
        call(&self.repo.login, method, &self.api(rest), body).await
    }

    async fn get(&self) -> Result<Value, String> {
        self.ask(Method::GET, "", None).await
    }

    /// All pages of a list.
    async fn list(&self, rest: &str) -> Result<Vec<Value>, String> {
        let mut all = vec![];
        for page in 1..=30 {
            let path = format!("v4/{}?per_page=100&page={page}", self.api(rest));
            let res = send(&self.repo.login, Method::GET, &path, None).await?;
            let more = res.headers().get("x-next-page").and_then(|v| v.to_str().ok()).is_some_and(|v| !v.is_empty());
            let v: Value = res.json().await.map_err(|_| "GitLab's answer could not be read.")?;
            all.extend(v.as_array().cloned().unwrap_or_default());
            if !more {
                break;
            }
        }
        Ok(all)
    }

    pub async fn head(&self) -> Option<String> {
        let v = tokio::time::timeout(Duration::from_secs(10), self.get()).await.ok()?.ok()?;
        v["sha"].as_str().filter(|s| !s.is_empty()).map(String::from)
    }

    pub async fn status(&self) -> Result<PullRequest, String> {
        let (v, approvals) = tokio::join!(self.get(), self.ask(Method::GET, "/approvals", None));
        let v = v?;
        let approved = approvals.is_ok_and(|a| a["approved_by"].as_array().is_some_and(|a| !a.is_empty()));
        Ok(PullRequest {
            url: self.repo.url(&v),
            number: self.iid,
            state: state(&v),
            is_draft: v["draft"] == true,
            checks: if self.is_current(&v).await { checks(v["head_pipeline"]["status"].as_str()) } else { "pending".into() },
            review: review(v["detailed_merge_status"].as_str(), approved),
            conflicts: v["has_conflicts"] == true,
            base: text(&v["target_branch"]),
            checked_at: now_ms(),
            merged_at: crate::desk::iso_time(&text(&v["merged_at"])),
        })
    }

    /// Whether the newest pipeline is about the newest commit. Right after a push it can still be the one before.
    async fn is_current(&self, mr: &Value) -> bool {
        let p = &mr["head_pipeline"];
        if p.is_null() || p["sha"] == mr["sha"] {
            return true;
        }
        // Some projects test the result of merging, which is a commit on top of it.
        let Some(sha) = p["sha"].as_str().filter(|s| s.chars().all(|c| c.is_ascii_hexdigit())) else { return false };
        let commit = call(&self.repo.login, Method::GET, &self.repo.api(&format!("repository/commits/{sha}")), None).await;
        commit.is_ok_and(|c| c["parent_ids"].as_array().is_some_and(|p| p.contains(&mr["sha"])))
    }

    /// See `integrations::failed_checks`.
    pub async fn failed_checks(&self, sha: &str, cwd: &Path) -> Result<Checks, String> {
        let v = self.get().await?;
        let p = &v["head_pipeline"];
        if checks(p["status"].as_str()) == "pending" {
            return Ok(Checks::Wait);
        }
        let head = v["sha"].as_str().unwrap_or("");
        if head != sha {
            let older = head.is_empty() || run("git", &["merge-base", "--is-ancestor", head, sha], cwd).await.is_ok();
            return Ok(if older { Checks::Wait } else { Checks::Moved });
        }
        let status = text(&p["status"]).to_lowercase();
        if checks(Some(&status)) != "fail" || !self.is_current(&v).await {
            return Ok(Checks::Wait);
        }
        let (login, project) = (&self.repo.login, p["project_id"].as_u64().unwrap_or(0));
        let jobs = call(login, Method::GET, &format!("projects/{project}/pipelines/{}/jobs?per_page=100&scope[]=failed", p["id"]), None).await?;
        let mut out = String::new();
        for j in jobs.as_array().into_iter().flatten().filter(|j| j["allow_failure"] != true).take(4) {
            let path = format!("v4/projects/{project}/jobs/{}/trace", j["id"]);
            let log = match send(login, Method::GET, &path, None).await {
                Ok(res) => res.text().await.unwrap_or_default(),
                Err(why) => format!("The log could not be read: {why}"),
            };
            out += &format!("## {} failed\n{}\n\n", text(&j["name"]), crate::engine::tail(&plain(&log), 6000));
        }
        if out.is_empty() {
            out = match status.as_str() {
                "canceled" => "The pipeline was canceled before it finished. No job failed.".into(),
                _ => format!("The pipeline failed without a failed job. {}", text(&p["yaml_errors"])),
            };
        }
        Ok(Checks::Failed(out))
    }

    /// Merge it the way the project does, only if it still points at `sha`.
    pub async fn merge(&self, sha: &str) -> Result<(), String> {
        let mut draft = None;
        let merged = self.merge_ready(sha, &mut draft).await;
        // It was only taken out of draft to be merged. Someone may have given it another title since.
        if let (Err(_), Some((was, ready))) = (&merged, draft)
            && self.get().await.is_ok_and(|v| v["title"] == ready && v["state"] == "opened")
        {
            let _ = self.ask(Method::PUT, "", Some(json!({ "title": was }))).await;
        }
        merged
    }

    /// `draft` becomes the title it had as a draft, and the one it got instead.
    async fn merge_ready(&self, sha: &str, draft: &mut Option<(String, String)>) -> Result<(), String> {
        let mut status = String::new();
        // Taking it out of draft makes GitLab check it again, which takes a moment.
        for _ in 0..10 {
            let v = self.get().await?;
            if v["sha"] != sha {
                return Err("someone pushed another commit to it.".into());
            }
            status = text(&v["detailed_merge_status"]);
            if v["draft"] == true {
                let title = text(&v["title"]);
                let ready = ["Draft:", "[Draft]", "(Draft)"].iter().find_map(|d| title.get(..d.len()).filter(|t| t.eq_ignore_ascii_case(d)).map(|_| title[d.len()..].trim()));
                let ready = ready.filter(|t| !t.is_empty()).ok_or("it is still a draft.")?;
                // Noted first: the change can arrive even if its answer does not.
                *draft = Some((title.clone(), ready.to_string()));
                self.ask(Method::PUT, "", Some(json!({ "title": ready }))).await?;
            } else if !matches!(status.as_str(), "checking" | "unchecked" | "preparing" | "approvals_syncing" | "draft_status") {
                break;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        if !matches!(status.as_str(), "mergeable" | "") {
            return Err(format!("GitLab says: {}.", status.replace('_', " ")));
        }
        self.ask(Method::PUT, "/merge", Some(json!({ "sha": sha }))).await.map(|_| ())
    }

    /// It and everything it changes.
    pub async fn view(&self) -> Result<PrView, String> {
        // Someone may push between the two questions, so ask again until both are about the same commit.
        let mut v = self.get().await?;
        for _ in 0..3 {
            let files = self.list("/diffs").await?;
            let now = self.get().await?;
            if now["sha"] == v["sha"] {
                let mut out = PrView {
                    url: self.repo.url(&v),
                    number: self.iid,
                    title: text(&v["title"]),
                    body: text(&v["description"]),
                    author: text(&v["author"]["username"]),
                    state: state(&v),
                    is_draft: v["draft"] == true,
                    base: text(&v["target_branch"]),
                    branch: text(&v["source_branch"]),
                    head: text(&v["sha"]),
                    ..Default::default()
                };
                read_files(&mut out, &files);
                return Ok(out);
            }
            v = now;
        }
        Err("Someone is pushing to it right now. Try again in a moment.".into())
    }

    /// A file at one commit.
    pub async fn file(&self, sha: &str, path: &str) -> Result<String, String> {
        let at = format!("v4/{}", self.repo.api(&format!("repository/files/{}/raw?ref={sha}", encode(path))));
        send(&self.repo.login, Method::GET, &at, None).await?.text().await.map_err(|e| net_error("GitLab", e))
    }

    pub async fn describe(&self, body: &str) -> Result<(), String> {
        self.ask(Method::PUT, "", Some(json!({ "description": body }))).await.map(|_| ())
    }

    pub async fn comment(&self, body: &str) -> Result<(), String> {
        self.ask(Method::POST, "/notes", Some(json!({ "body": body }))).await.map(|_| ())
    }

    /// Post what the user wrote about lines, all of it or nothing.
    pub async fn talks(&self) -> Result<Vec<Talk>, String> {
        let query = format!("query($path: ID!) {{ project(fullPath: $path) {{ mergeRequest(iid: \"{}\") {{ {TALK} }} }} }}", self.iid);
        let v = self.repo.graphql(&query).await?;
        Ok(waiting(&v["mergeRequest"], &self.repo.login.user).talks)
    }

    /// Every open thread, whoever started it.
    pub async fn review_talks(&self) -> Result<Vec<Talk>, String> {
        let (mut all, mut after) = (vec![], String::new());
        for _ in 0..20 {
            let talk = TALK.replacen("first: 60) {", &format!("first: 60{after}) {{ pageInfo {{ hasNextPage endCursor }}"), 1);
            let v = self.repo.graphql(&format!("query($path: ID!) {{ project(fullPath: $path) {{ mergeRequest(iid: \"{}\") {{ {talk} }} }} }}", self.iid)).await?;
            let mr = &v["mergeRequest"];
            if !mr["discussions"]["nodes"].is_array() {
                return Err("GitLab's answer could not be read.".into());
            }
            all.extend(waiting(mr, "").talks);
            let page = &mr["discussions"]["pageInfo"];
            if page["hasNextPage"] != true {
                break;
            }
            after = format!(", after: {}", page["endCursor"]);
        }
        let url = format!("https://{}/{}{MR}{}", self.repo.login.host, self.repo.path, self.iid);
        all.iter_mut().for_each(|t| t.url = format!("{url}{}", t.url));
        Ok(all)
    }

    pub async fn answer(&self, t: &Talk, reply: &str) -> Result<(), String> {
        self.ask(Method::POST, &format!("/discussions/{}/notes", t.id), Some(json!({ "body": reply }))).await.map(|_| ())
    }

    pub async fn post(&self, req: &ReviewPost) -> Result<String, String> {
        let v = self.get().await?;
        let refs = &v["diff_refs"];
        if refs["head_sha"] != req.sha.as_str() {
            return Err("The merge request has changed since you read it. Nothing was posted. Refresh the changes and check your comments.".into());
        }
        let files = if req.comments.is_empty() { vec![] } else { self.list("/diffs").await? };
        let mut drafts = vec![];
        if !req.body.trim().is_empty() {
            drafts.push(json!({ "note": req.body.trim() }));
        }
        for c in &req.comments {
            let at = position(refs, &files, c).ok_or_else(|| format!("{}:{} is not part of the change. Nothing was posted. Refresh and try again.", c.path, c.line))?;
            drafts.push(json!({ "note": c.body.trim(), "position": at }));
        }
        // Drafts are only visible to the user. Once GitLab took all of them, they are published.
        let mut ids = vec![];
        for d in drafts {
            match self.ask(Method::POST, "/draft_notes", Some(d)).await {
                Ok(made) => ids.push(made["id"].as_u64().unwrap_or(0)),
                Err(why) => {
                    for id in ids {
                        let _ = self.ask(Method::DELETE, &format!("/draft_notes/{id}"), None).await;
                    }
                    return Err(format!("{why} Nothing was posted."));
                }
            }
        }
        for (i, id) in ids.iter().enumerate() {
            self.ask(Method::PUT, &format!("/draft_notes/{id}/publish"), None).await.map_err(|why| {
                format!("{why} {i} of {} comments were posted. The others are waiting as drafts on GitLab, so publish them there.", ids.len())
            })?;
        }
        Ok(self.repo.url(&v))
    }

    /// What the agent asks for with `pr_read`.
    pub async fn read(&self, part: &str) -> Result<String, String> {
        match part {
            "diff" => Ok(self.view().await?.diff),
            "checks" => {
                let v = self.get().await?;
                let p = &v["head_pipeline"];
                if p.is_null() {
                    return Ok("No pipeline ran for this merge request.".into());
                }
                let jobs = call(&self.repo.login, Method::GET, &format!("projects/{}/pipelines/{}/jobs?per_page=100", p["project_id"], p["id"]), None).await?;
                let jobs: Vec<String> = jobs.as_array().into_iter().flatten().map(|j| format!("{}\t{}\t{}", text(&j["name"]), text(&j["status"]), text(&j["web_url"]))).collect();
                Ok(format!("Pipeline: {}\n{}", text(&p["status"]), jobs.join("\n")))
            }
            _ => {
                let (v, talk) = tokio::join!(self.get(), self.list("/discussions"));
                let v = v?;
                let mut out = format!(
                    "title:\t{}\nstate:\t{}\nauthor:\t{}\nbranch:\t{} into {}\n--\n{}\n",
                    text(&v["title"]), state(&v), text(&v["author"]["username"]), text(&v["source_branch"]), text(&v["target_branch"]), text(&v["description"])
                );
                for n in talk?.iter().flat_map(|d| d["notes"].as_array().cloned().unwrap_or_default()).filter(|n| n["system"] != true) {
                    let at = n["position"]["new_path"].as_str().map(|p| format!(" on {p}:{}", n["position"]["new_line"].as_u64().or(n["position"]["old_line"].as_u64()).unwrap_or(0))).unwrap_or_default();
                    let settled = if n["resolved"] == true { " (resolved)" } else { "" };
                    out += &format!("--\n{}{at}{settled}:\n{}\n", text(&n["author"]["username"]), text(&n["body"]));
                }
                Ok(out)
            }
        }
    }
}

fn state(v: &Value) -> String {
    match v["state"].as_str() {
        Some("merged") => "MERGED",
        Some("opened" | "locked") => "OPEN",
        _ => "CLOSED",
    }
    .into()
}

/// In the same shape as git's own diff.
fn read_files(out: &mut PrView, files: &[Value]) {
    for f in files {
        let (path, old, diff) = (text(&f["new_path"]), text(&f["old_path"]), f["diff"].as_str().unwrap_or(""));
        let status = match () {
            _ if f["new_file"] == true => "A",
            _ if f["deleted_file"] == true => "D",
            _ if f["renamed_file"] == true => "R",
            _ => "M",
        };
        out.diff += &format!("diff --git a/{path} b/{path}\n");
        if status == "R" {
            out.diff += &format!("rename from {old}\n");
        }
        // Hunks only, without the lines that name the files.
        let count = |c: char| diff.lines().filter(|l| l.starts_with(c)).count() as u64;
        if diff.is_empty() || out.diff.len() + diff.len() > crate::pr::MAX_DIFF {
            if status != "R" || !diff.is_empty() || f["too_large"] == true {
                out.diff += "Binary files, or changes too large to show here\n";
            }
        } else {
            out.diff += diff;
            if !diff.ends_with('\n') {
                out.diff.push('\n');
            }
        }
        out.files.push(FileChange { path, status: status.into(), additions: count('+'), deletions: count('-') });
    }
}

/// GitLab wants both line numbers of a line that did not change.
fn position(refs: &Value, files: &[Value], c: &LineComment) -> Option<Value> {
    let f = files.iter().find(|f| f["new_path"] == c.path.as_str())?;
    let mut at = json!({
        "position_type": "text", "base_sha": refs["base_sha"], "start_sha": refs["start_sha"], "head_sha": refs["head_sha"],
        "old_path": f["old_path"], "new_path": f["new_path"],
    });
    let (mut old, mut new) = (0, 0);
    for l in f["diff"].as_str()?.lines() {
        if let Some(h) = l.strip_prefix("@@ -") {
            let first = |s: &str| s.split([',', ' ']).next().and_then(|n| n.parse::<u64>().ok());
            (old, new) = (first(h)?, first(h.split_once(" +")?.1)?);
            continue;
        }
        let (in_old, in_new) = match l.chars().next() {
            Some('+') => (false, true),
            Some('-') => (true, false),
            Some('\\') => continue,
            _ => (true, true),
        };
        if (c.side == "LEFT" && in_old && old == c.line) || (c.side == "RIGHT" && in_new && new == c.line) {
            if in_old {
                at["old_line"] = json!(old);
            }
            if in_new {
                at["new_line"] = json!(new);
            }
            return Some(at);
        }
        old += u64::from(in_old);
        new += u64::from(in_new);
    }
    None
}

/// A job's log without colors and GitLab's own marks.
fn plain(log: &str) -> String {
    let mut out = String::with_capacity(log.len());
    let mut chars = log.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            out.push(c);
        } else if chars.next_if_eq(&'[').is_some() {
            while chars.next().is_some_and(|c| !c.is_ascii_alphabetic()) {}
        }
    }
    // Only what a terminal would still show of a line that was written over.
    let shown = |l: &str| l.trim_end_matches('\r').rsplit('\r').next().unwrap_or("").to_string();
    out.lines().map(shown).filter(|l| !l.starts_with("section_start:") && !l.starts_with("section_end:")).collect::<Vec<_>>().join("\n")
}

fn encode(path: &str) -> String {
    path.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remotes_and_hosts() {
        for (remote, want) in [
            ("https://gitlab.com/acme/shop.git\n", Some("acme/shop")),
            ("https://me:pass@gitlab.com/acme/web/shop/", Some("acme/web/shop")),
            ("git@gitlab.com:acme/web/shop.git", Some("acme/web/shop")),
            ("ssh://git@gitlab.com:2222/acme/shop", Some("acme/shop")),
            ("ssh://git@altssh.gitlab.com:443/acme/shop.git", Some("acme/shop")),
            ("git@github.com:gitlab.com/shop.git", None),
            ("https://evil.com/gitlab.com/shop", None),
            ("https://gitlab.com.evil.com/a/b", None),
            ("https://gitlab.com/../b", None),
            ("/srv/gitlab.com/a/b", None),
        ] {
            assert_eq!(path_in(remote, "gitlab.com").as_deref(), want, "{remote}");
        }
        assert_eq!(path_in("ssh://git@git.acme.com/a/b", "git.acme.com:8443").as_deref(), Some("a/b"));
        assert_eq!((host("", "gitlab.com", "").unwrap(), host("https://Git.acme.com/dash?x", "", "").unwrap(), host("git.acme.com:8443", "", "").unwrap()), ("gitlab.com".into(), "git.acme.com".into(), "git.acme.com:8443".into()));
        for bad in ["http://git.acme.com", "localhost", "a b.com", "me@git.acme.com", "git.acme.com:x"] {
            assert!(host(bad, "gitlab.com", "GitLab").is_err(), "{bad}");
        }
    }

    #[test]
    fn comments_get_both_line_numbers_where_nothing_changed() {
        let refs = json!({ "base_sha": "b", "start_sha": "s", "head_sha": "h" });
        let files = [json!({ "old_path": "a.rs", "new_path": "b.rs", "diff": "@@ -3,3 +3,4 @@ fn x\n same\n-gone\n+new\n+more\n end\n\\ No newline at end of file\n@@ -20 +21 @@\n-x\n+y\n" })];
        let at = |side: &str, line| position(&refs, &files, &LineComment { path: "b.rs".into(), line, side: side.into(), body: "x".into() }).map(|p| (p["old_line"].as_u64(), p["new_line"].as_u64()));
        assert_eq!(at("RIGHT", 3), Some((Some(3), Some(3))));
        assert_eq!((at("RIGHT", 4), at("RIGHT", 5), at("RIGHT", 6)), (Some((None, Some(4))), Some((None, Some(5))), Some((Some(5), Some(6)))));
        assert_eq!((at("LEFT", 4), at("LEFT", 5), at("LEFT", 20), at("RIGHT", 21)), (Some((Some(4), None)), Some((Some(5), Some(6))), Some((Some(20), None)), Some((None, Some(21)))));
        assert_eq!((at("RIGHT", 7), at("RIGHT", 20), at("LEFT", 1)), (None, None, None));
    }

    #[test]
    fn only_people_who_may_change_the_project_are_heard() {
        let n = |id: &str, who: &str, level: Value| json!({ "id": id, "body": format!("by {who}"), "createdAt": "2026-01-01T00:00:00Z", "system": false, "author": { "username": who, "bot": who.ends_with("bot") || who == "GitLabDuo" }, "maxAccessLevelOfAuthor": level, "position": { "filePath": "a.rs", "newLine": 4 } });
        let d = |resolved: bool, notes: Vec<Value>| json!({ "resolvable": true, "resolved": resolved, "notes": { "nodes": notes } });
        let m = json!({ "discussions": { "nodes": [
            d(false, vec![n("1", "lena", json!("Developer")), n("2", "stranger", Value::Null)]),
            d(false, vec![n("3", "lena", json!("Owner")), n("4", "me", json!("Owner"))]),
            d(true, vec![n("5", "lena", json!("Developer"))]),
            d(false, vec![n("6", "stranger", json!("Guest"))]),
            d(false, vec![n("7", "evilbot", Value::Null)]),
            d(false, vec![n("8", "GitLabDuo", Value::Null)]),
        ] } });
        let c = waiting(&m, "me");
        assert_eq!((c.open, c.ids), (2, vec!["1".to_string(), "8".into()]));
        assert_eq!(c.text, "## a.rs:4\nlena: by lena\n\n## a.rs:4\nGitLabDuo: by GitLabDuo");
    }

    #[test]
    fn logs_are_plain() {
        let log = "\x1b[0KRunning\x1b[0;m\r\nsection_start:1:a[collapsed=true]\r\x1b[0K\x1b[32m$ cargo test\x1b[0m\nsection_end:1:a\r\x1b[0K\n10%\r100%\r\nfailed é";
        assert_eq!(plain(log), "Running\n$ cargo test\n100%\nfailed é");
    }
}
