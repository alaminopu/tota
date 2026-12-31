//! Things a task prepared to send: replies, issues, comments, reviews. The
//! agent only writes them. Where they go is decided here, and they leave when
//! the user says so, or when a setting they chose does.

use crate::engine::Engine;
use crate::git::has_credential;
use crate::integrations as api;
use crate::pr::{self, ReviewPost};
use crate::store::{Earlier, Finding, Point, Proposal, Report, Run, Source, Status, WalkStep};
use crate::util::{now_ms, run as exec};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_READY: usize = 5;
const MAX_BODY: usize = 20_000;
/// Windows allows about 32,000 characters in a whole command line.
const MAX_REVIEW: usize = 28_000;
const MAX_STEPS: usize = 12;
const MAX_FINDINGS: usize = 30;
/// Of each kind. These are to be read at a glance.
const MAX_POINTS: usize = 8;

/// Something this run can prepare, and where that would go.
pub struct Offer {
    pub kind: &'static str,
    pub target: String,
}

pub async fn offers(e: &Engine, r: &Run) -> Vec<Offer> {
    let mut out = vec![];
    let mut add = |kind, target: String| out.push(Offer { kind, target });
    if let Some(s) = source(r, "slack").filter(|s| api::slack_connected(e) && !s.channel.is_empty()) {
        add("slack_reply", or(&s.label, "Slack"));
    }
    if api::linear_connected(e) {
        if let Some(s) = source(r, "linear").filter(|s| !s.id.is_empty()) {
            add("linear_comment", or(&s.label, "Linear"));
        }
        // Without a chosen team the only one is looked up when sending.
        add("linear_issue", or(&e.config().team_for(&r.workspace), "Linear"));
    }
    if crate::jira::connected(e) {
        if let Some(s) = source(r, "jira").filter(|s| !s.id.is_empty()) {
            add("jira_comment", or(&s.label, "Jira"));
        }
        add("jira_issue", or(&e.config().jira_project_for(&r.workspace), "Jira"));
    }
    if let Some(s) = source(r, "sentry").filter(|s| !s.id.is_empty() && crate::sentry::connected(e)) {
        add("sentry_comment", or(&s.label, "Sentry"));
    }
    if let Some(repo) = crate::gitlab::here(e, Path::new(&r.workspace)).await {
        add("gitlab_issue", repo.path);
    }
    let remote = exec("git", &["remote", "get-url", "origin"], Path::new(&r.workspace)).await.unwrap_or_default();
    if let Some(repo) = github_repo(&remote) {
        add("github_issue", repo);
    }
    out
}

/// The pull request a task is about.
fn pull(r: &Run) -> Option<&Source> {
    r.source.as_ref().filter(|s| s.is_pull())
}

fn source<'a>(r: &'a Run, kind: &str) -> Option<&'a Source> {
    r.source.as_ref().filter(|s| s.kind == kind)
}

fn or(s: &str, other: &str) -> String {
    if s.is_empty() { other.into() } else { s.into() }
}

fn is_issue(kind: &str) -> bool {
    matches!(kind, "linear_issue" | "jira_issue" | "github_issue" | "gitlab_issue")
}

/// `owner/name` from a remote's address, with the host in front when it is not github.com.
pub fn github_repo(remote: &str) -> Option<String> {
    let rest = remote.trim().split_once("://").map_or(remote.trim(), |(_, r)| r);
    let end = rest.find('/').unwrap_or(rest.len());
    let rest = rest[..end].rfind('@').map_or(rest, |i| &rest[i + 1..]);
    let (host, path) = rest.split_once(['/', ':'])?;
    let path = path.trim_end_matches('/').trim_end_matches(".git");
    let mut parts = path.rsplit('/').filter(|p| !p.is_empty());
    let (name, owner) = (parts.next()?, parts.next()?);
    if !host.contains("github") {
        return None;
    }
    // A host without a dot is an alias from the user's ssh settings.
    let own_server = host.contains('.') && !matches!(host, "github.com" | "www.github.com" | "ssh.github.com");
    Some(if own_server { format!("{host}/{owner}/{name}") } else { format!("{owner}/{name}") })
}

// ---- what the agent hands in -------------------------------------------------

/// Answer the agent's `propose` tool.
pub fn propose(e: &Engine, run: &str, offers: &[Offer], args: &Value) -> Value {
    reply(e.get_run(run).and_then(|r| prepare(offers, args).map(|p| (r, p))).and_then(|(r, p)| {
        let waits = r.auto_send && !(r.untrusted && is_issue(&p.kind));
        let target = p.target.clone();
        add(e, run, p)?;
        Ok(if waits {
            format!("Ready for {target}. Nothing was sent yet: it goes out when this task finishes. Proposing it again replaces it.")
        } else {
            format!("Ready for {target}. Nothing was sent: the user will see it and decide. Proposing it again replaces it.")
        })
    }))
}

/// Answer the agent's `submit_review` tool.
pub fn report(e: &Engine, run: &str, args: &Value) -> Value {
    reply(e.get_run(run).and_then(|r| {
        if r.mode != "review" {
            return Err("Only reviews have a report.".into());
        }
        let mut report = parse_report(args)?;
        report.earlier = crate::again::answers(&r.before.items, &crate::again::commit(r.reviewed_sha.as_deref(), &r.before), args)?;
        report.missed = r.before.miss.clone();
        (report.at, report.sha) = (now_ms(), crate::again::commit(r.reviewed_sha.as_deref(), &r.before));
        let body = render(&report);
        e.update(run, |r| r.report = Some(report));
        if let Some(s) = pull(&r) {
            add(e, run, Proposal { kind: "pr_review".into(), target: Source::pull(s.url.clone(), s.id.parse().unwrap_or(0)).label, body, ..Default::default() })?;
        }
        Ok("Recorded. The user sees the report, so close with one line.".into())
    }))
}

pub(crate) fn reply(r: Result<String, String>) -> Value {
    match r {
        Ok(text) => json!({ "ok": true, "text": text }),
        Err(text) => json!({ "ok": false, "text": text }),
    }
}

fn prepare(offers: &[Offer], args: &Value) -> Result<Proposal, String> {
    let s = |k: &str| args[k].as_str().unwrap_or("").trim().to_string();
    let kind = s("kind");
    let Some(offer) = offers.iter().find(|o| o.kind == kind) else {
        let why = match kind.as_str() {
            "slack_reply" => "This task did not come from a Slack thread, so there is nothing to reply to.",
            "linear_comment" => "This task did not come from a Linear issue, so there is nothing to comment on.",
            "linear_issue" => "Linear is not connected.",
            "jira_comment" => "This task did not come from a Jira issue, so there is nothing to comment on.",
            "jira_issue" => "Jira is not connected.",
            "sentry_comment" => "This task did not come from a Sentry error, so there is nothing to comment on.",
            "github_issue" => "This project is not on GitHub.",
            _ => "There is no such kind.",
        };
        let can = offers.iter().map(|o| o.kind).collect::<Vec<_>>().join(", ");
        return Err(format!("{why} You can prepare: {}. Otherwise put it in your answer.", or(&can, "nothing here")));
    };
    let (title, mut body) = (line(&s("title"), 200), clip(&s("body"), MAX_BODY));
    if body.is_empty() {
        return Err("Write the body first.".into());
    }
    if is_issue(&kind) && title.is_empty() {
        return Err("An issue needs a title.".into());
    }
    if kind == "slack_reply" {
        // Alerting a whole channel is up to the user.
        for who in ["channel", "here", "everyone"] {
            body = body.replace(&format!("<!{who}>"), who).replace(&format!("<!{who}|"), &format!("<{who}|"));
        }
    }
    let title = if is_issue(&kind) { title } else { String::new() };
    Ok(Proposal { kind, target: offer.target.clone(), title, body, ..Default::default() })
}

/// Keep a new proposal, in place of a ready one for the same thing.
fn add(e: &Engine, run: &str, mut p: Proposal) -> Result<(), String> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    p.id = format!("p{}-{}", now_ms(), SEQ.fetch_add(1, Ordering::Relaxed));
    p.state = "ready".into();
    // Held throughout, so nothing can start sending what is being replaced.
    let sending = e.sending.lock().unwrap();
    let replaces = |old: &Proposal, id: &str| {
        let same = old.kind == p.kind && old.target == p.target && old.title.eq_ignore_ascii_case(&p.title);
        same && old.state == "ready" && !sending.contains(&key(id, &old.id))
    };
    e.update(run, |r| {
        let id = r.id.clone();
        let ready = r.proposals.iter().filter(|o| o.state == "ready" && !replaces(o, &id)).count();
        // Tota's own review comment always fits.
        let kept = p.kind != "pr_review" && r.mode == "review" && pull(r).is_some() && !r.proposals.iter().any(|o| o.kind == "pr_review" && o.state == "ready");
        if p.kind != "pr_review" && ready + kept as usize >= MAX_READY {
            return Err(format!("There are already {ready} things waiting for the user. Leave it at that, and mention the rest in your answer."));
        }
        r.proposals.retain(|o| !replaces(o, &id));
        r.proposals.push(p.clone());
        Ok(())
    })
    .unwrap_or_else(|| Err("That task no longer exists.".into()))
}

pub(crate) fn clip(s: &str, max: usize) -> String {
    let s = s.trim();
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", s[..i].trim_end()),
        None => s.into(),
    }
}

/// Clipped, and on one line.
pub(crate) fn line(s: &str, max: usize) -> String {
    clip(&s.split_whitespace().collect::<Vec<_>>().join(" "), max)
}

fn one_of(given: String, known: [&str; 3], other: &str) -> String {
    let given = given.trim().to_lowercase();
    if known.contains(&given.as_str()) { given } else { other.to_string() }
}

/// A path as the agent gave it.
fn file(f: &str) -> String {
    line(f.trim().trim_start_matches("./"), 300).replace('`', "")
}

/// The problems in a review, the serious ones first.
pub(crate) fn findings(v: &Value) -> Vec<Finding> {
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let mut findings: Vec<Finding> = v["findings"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            let detail = clip(&s(f, "detail"), 2000);
            Finding {
                severity: one_of(s(f, "severity"), SEVERITIES.map(|(id, _)| id), "warning"),
                title: Some(line(&s(f, "title"), 200)).filter(|t| !t.is_empty()).unwrap_or_else(|| line(detail.lines().next().unwrap_or(""), 200)),
                file: file(&s(f, "file")),
                line: f["line"].as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0),
                detail,
                fix: clip(&s(f, "fix"), 2000),
            }
        })
        .filter(|f| !f.title.is_empty())
        .collect();
    // Sorted before cutting, so the serious ones are never cut.
    findings.sort_by_key(|f| SEVERITIES.iter().position(|(id, _)| *id == f.severity));
    findings.truncate(MAX_FINDINGS);
    findings
}

/// Short points about the change. None if they were not given, which is not the same as there being none.
fn points(v: &Value) -> Option<Vec<Point>> {
    let given = v.as_array()?;
    let one = |p: &Value| Point {
        text: line(p["text"].as_str().unwrap_or(""), 400),
        file: file(p["file"].as_str().unwrap_or("")),
        line: p["line"].as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0),
    };
    let all: Vec<Point> = given.iter().map(one).filter(|p| !p.text.is_empty()).take(MAX_POINTS).collect();
    (given.is_empty() || !all.is_empty()).then_some(all)
}

fn parse_report(v: &Value) -> Result<Report, String> {
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let summary = clip(&s(v, "summary"), 1500);
    if summary.is_empty() {
        return Err("The report needs a summary.".into());
    }
    let walkthrough = v["walkthrough"].as_array().into_iter().flatten().map(|w| WalkStep {
        title: line(&s(w, "title"), 160),
        text: clip(&s(w, "text"), 3000),
        files: w["files"].as_array().into_iter().flatten().filter_map(Value::as_str).map(file).filter(|f| !f.is_empty()).take(20).collect(),
    });
    let tried = clip(&s(v, "tried"), 3000);
    let findings = findings(v);
    Ok(Report {
        verdict: one_of(s(v, "verdict"), ["approve", "comment", "changes"], "comment"),
        summary,
        walkthrough: walkthrough.filter(|w| !w.title.is_empty() || !w.text.is_empty()).take(MAX_STEPS).collect(),
        findings,
        tried,
        impact: points(&v["impact"]),
        breaking: points(&v["breaking"]),
        gaps: points(&v["gaps"]),
        ..Default::default()
    })
}

const SEVERITIES: [(&str, &str); 3] = [("critical", "Critical"), ("warning", "Warnings"), ("nit", "Nits")];

fn place(file: &str, at: Option<u32>) -> String {
    match (file, at) {
        ("", _) => String::new(),
        (file, Some(n)) => format!(" (`{file}:{n}`)"),
        (file, None) => format!(" (`{file}`)"),
    }
}

/// The report as a comment on the pull request.
fn render(r: &Report) -> String {
    let mut out = r.summary.clone();
    let mut left_out = 0;
    let mut add = |heading: &str, items: Vec<String>| {
        let mut first = true;
        for item in items {
            if out.chars().count() + item.chars().count() > MAX_REVIEW {
                left_out += 1;
                continue;
            }
            if std::mem::take(&mut first) {
                out += &format!("\n\n### {heading}");
            }
            out += &format!("\n\n- {item}");
        }
    };
    // A comment is on the page already, so it is pointed to instead of repeated.
    let about = |i: &Earlier| {
        let title = i.title.replace("**", "");
        let what = match (i.kind.as_str(), i.url.as_str()) {
            ("comment", "") => format!("Comment by {}", or(&i.by, "someone")),
            ("comment", url) => format!("[Comment by {}]({url})", or(&i.by, "someone")),
            _ => format!("**{title}**"),
        };
        format!("{what}{}: {}", place(&i.file, i.line), i.proof)
    };
    let of = |state: &str| r.earlier.iter().filter(|i| i.state == state).map(about).collect::<Vec<_>>();
    add("Still open", of("open"));
    let indent = |s: &str| s.lines().map(|l| if l.is_empty() { String::new() } else { format!("  {l}") }).collect::<Vec<_>>().join("\n");
    for (id, heading) in SEVERITIES {
        let one = |f: &Finding| {
            let mut item = format!("**{}**{}", f.title.replace("**", ""), place(&f.file, f.line));
            if !f.detail.is_empty() && f.detail != f.title {
                item += &format!("\n\n{}", indent(&f.detail));
            }
            if !f.fix.is_empty() {
                item += &format!("\n\n{}", indent(&format!("**Fix:** {}", f.fix)));
            }
            item
        };
        add(heading, r.findings.iter().filter(|f| f.severity == id).map(one).collect());
    }
    let short = |all: &Option<Vec<Point>>| all.iter().flatten().map(|p| format!("{}{}", p.text, place(&p.file, p.line))).collect::<Vec<_>>();
    add("Breaking changes", short(&r.breaking));
    add("Gaps", short(&r.gaps));
    add("Fixed since", of("fixed"));
    add("No longer applies", of("gone"));
    if left_out > 0 {
        out += &format!("\n\n{left_out} more did not fit here.");
    }
    out
}

// ---- sending -------------------------------------------------------------------

fn key(run: &str, id: &str) -> String {
    format!("{run}/{id}")
}

/// Marks a proposal as on its way, so a second click can't send it twice.
struct Sending<'a>(&'a Engine, String);
impl Drop for Sending<'_> {
    fn drop(&mut self) {
        self.0.sending.lock().unwrap().remove(&self.1);
    }
}

fn claim<'a>(e: &'a Engine, run: &str, id: &str) -> Result<(Sending<'a>, Run, Proposal), String> {
    let mut sending = e.sending.lock().unwrap();
    let r = e.get_run(run)?;
    let p = r.proposals.iter().find(|p| p.id == id).cloned().ok_or("The agent replaced this with a newer version. Look at that one first.")?;
    if p.state != "ready" {
        return Err("This was already sent or dismissed.".into());
    }
    if !sending.insert(key(run, id)) {
        return Err("This is already being sent.".into());
    }
    Ok((Sending(e, key(run, id)), r, p))
}

fn edit(e: &Engine, run: &str, id: &str, f: impl FnOnce(&mut Proposal)) -> Option<Proposal> {
    e.update(run, |r| {
        let p = r.proposals.iter_mut().find(|p| p.id == id)?;
        f(p);
        Some(p.clone())
    })?
}

/// Send one proposal, with the user's edits.
pub async fn send(e: &Arc<Engine>, run: &str, id: &str, title: &str, body: &str) -> Result<Proposal, String> {
    send_with(e, run, id, title, body, None).await
}

/// Post what the user wrote about a pull request, with the task's own draft if there is one. Says where it is.
pub async fn post_review(e: &Arc<Engine>, req: ReviewPost) -> Result<String, String> {
    if req.body.trim().is_empty() && req.comments.is_empty() {
        return Err("Write something first.".into());
    }
    if req.comments.iter().any(|c| secret(e, &c.body)) {
        return Err(SECRET.into());
    }
    if let (Some(run), Some(id)) = (&req.run, &req.proposal) {
        return Ok(send_with(e, run, id, "", &req.body, Some(&req)).await?.url);
    }
    if secret(e, &req.body) {
        return Err(SECRET.into());
    }
    let mine = format!("review {}", req.url);
    if !e.sending.lock().unwrap().insert(mine.clone()) {
        return Err("This is already being sent.".into());
    }
    let _sending = Sending(e, mine);
    let url = pr::post(e, &req, Path::new(&req.workspace)).await.map_err(maybe_arrived)?;
    let number = req.url.split_once("/pull/").or(req.url.split_once("/merge_requests/")).and_then(|(_, n)| n.split(['/', '?', '#']).next()?.parse().ok()).unwrap_or(0);
    let name = Source::pull(req.url.clone(), number).label;
    let what = with_comments(&name, req.comments.len());
    e.audit("post_review", &what, req.run.as_deref());
    if let Some(run) = &req.run {
        e.say(run, "info", format!("Posted your review to {what}."));
    }
    Ok(url)
}

fn with_comments(target: &str, n: usize) -> String {
    match n {
        0 => target.into(),
        1 => format!("{target}, with 1 comment on the code"),
        n => format!("{target}, with {n} comments on the code"),
    }
}

/// After a timeout nobody knows, and sending twice is worse than looking.
fn maybe_arrived(why: String) -> String {
    let unsure = why.contains("in time") || why.contains("timed out");
    if unsure { format!("{why} It may have arrived anyway, so check before you send it again.") } else { why }
}

async fn send_with(e: &Arc<Engine>, run: &str, id: &str, title: &str, body: &str, review: Option<&ReviewPost>) -> Result<Proposal, String> {
    let (_sending, r, mut p) = claim(e, run, id)?;
    if review.is_some_and(|q| p.kind != "pr_review" || pull(&r).is_none_or(|s| s.url != q.url)) {
        return Err("That review is about another pull request.".into());
    }
    p.title = title.trim().into();
    p.body = body.trim().into();
    if p.body.is_empty() && review.is_none_or(|q| q.comments.is_empty()) {
        return Err("Write something first.".into());
    }
    if is_issue(&p.kind) && p.title.is_empty() {
        return Err("Give the issue a title.".into());
    }
    if exposes_credential(e, &p) {
        return Err(SECRET.into());
    }
    // Saved first, so a failure doesn't lose the user's edits.
    edit(e, run, id, |old| {
        old.title = p.title.clone();
        old.body = p.body.clone();
        old.error = None;
    });
    let sent = match deliver(e, &r, &p, review).await {
        Ok(sent) => sent,
        Err(why) => {
            let why = maybe_arrived(why);
            edit(e, run, id, |old| old.error = Some(why.clone()));
            return Err(why);
        }
    };
    p.state = "sent".into();
    p.error = None;
    p.url = sent.url;
    p.target = sent.target;
    edit(e, run, id, |old| *old = p.clone());
    let action = if p.kind == "pr_review" { "post_review" } else { &p.kind };
    e.audit(action, &format!("{}: {}", p.target, or(&p.title, &line(&p.body, 120))), Some(run));
    e.say(run, "info", sent.note);
    Ok(p)
}

struct Sent {
    url: String,
    target: String,
    note: String,
}

async fn deliver(e: &Engine, r: &Run, p: &Proposal, review: Option<&ReviewPost>) -> Result<Sent, String> {
    let from = |kind| source(r, kind).ok_or("Tota no longer knows where this goes.");
    let repo = Path::new(&r.workspace);
    let target = p.target.clone();
    Ok(match p.kind.as_str() {
        "slack_reply" => {
            let s = from("slack")?;
            api::slack_post(e, &s.channel, &s.ts, &p.body).await?;
            Sent { url: s.url.clone(), note: format!("Replied in {target}."), target }
        }
        "linear_comment" => {
            let url = api::linear_comment(e, &from("linear")?.id, &p.body).await?;
            Sent { url, note: format!("Commented on {target}."), target }
        }
        "linear_issue" => {
            let issue = api::linear_create(e, &e.config().team_for(&r.workspace), &p.title, &p.body).await?;
            Sent { note: format!("Created {} {}", issue.identifier, issue.url), url: issue.url, target: issue.team }
        }
        "jira_comment" => {
            let s = from("jira")?;
            let url = crate::jira::comment(e, &s.id, &s.label, &p.body).await?;
            Sent { url, note: format!("Commented on {target}."), target }
        }
        "jira_issue" => {
            let issue = crate::jira::create(e, &e.config().jira_project_for(&r.workspace), &p.title, &p.body).await?;
            Sent { note: format!("Created {} {}", issue.identifier, issue.url), url: issue.url, target: issue.team }
        }
        "github_issue" => {
            let url = api::github_issue(&target, &p.title, &p.body, repo).await?;
            Sent { note: format!("Opened {url}"), url, target }
        }
        "sentry_comment" => {
            let s = from("sentry")?;
            crate::sentry::comment(e, &s.id, &p.body).await?;
            Sent { url: s.url.clone(), note: format!("Commented on {target}."), target }
        }
        "gitlab_issue" => {
            let repo = crate::gitlab::here(e, repo).await.filter(|r| r.path == target).ok_or("GitLab is no longer connected for this project.")?;
            let url = repo.issue(&p.title, &p.body).await?;
            Sent { note: format!("Opened {url}"), url, target }
        }
        "pr_review" => {
            let s = pull(r).ok_or("Tota no longer knows where this goes.")?;
            if let Some(q) = review.filter(|q| !q.comments.is_empty()) {
                let url = pr::post(e, &ReviewPost { body: p.body.clone(), ..q.clone() }, repo).await?;
                return Ok(Sent { url, note: format!("Posted the review to {}.", with_comments(&target, q.comments.len())), target });
            }
            api::review_pr(e, s, &p.body, repo).await?;
            Sent { url: s.url.clone(), note: format!("Posted the review to {target}."), target }
        }
        other => return Err(format!("Tota can't send this: {other}")),
    })
}

const SECRET: &str = "This looks like it contains a password or key. Take it out before sending.";

fn exposes_credential(e: &Engine, p: &Proposal) -> bool {
    secret(e, &format!("{}\n{}", p.title, p.body))
}

pub(crate) fn secret(e: &Engine, text: &str) -> bool {
    let s = e.secrets();
    has_credential(text) || [s.slack_token, s.linear_api_key, s.jira.token, s.gitlab.token, s.sentry.token, s.calendar_url].iter().any(|k| !k.is_empty() && text.contains(k))
}

pub fn dismiss(e: &Engine, run: &str, id: &str) -> Result<(), String> {
    let sending = e.sending.lock().unwrap();
    if sending.contains(&key(run, id)) {
        return Err("This is already being sent.".into());
    }
    match edit(e, run, id, |p| {
        if p.state == "ready" {
            p.state = "dismissed".into();
        }
    }) {
        Some(p) if p.state == "sent" => Err("This was already sent.".into()),
        _ => Ok(()),
    }
}

// ---- without the user ------------------------------------------------------------

/// What goes out by itself now. Something that failed before may have arrived,
/// and fixing a pull request's checks is no reason to write to people again.
/// Text from outside can steer an agent, so then no new issues appear anywhere.
fn unattended(r: &Run) -> Vec<Proposal> {
    if !r.auto_send || r.auto_rounds > 0 {
        return vec![];
    }
    let goes = |p: &&Proposal| p.state == "ready" && p.error.is_none() && !(r.untrusted && is_issue(&p.kind));
    r.proposals.iter().filter(goes).cloned().collect()
}

/// Whether `auto_send` will say how it went.
pub fn sends_itself(r: &Run) -> bool {
    !unattended(r).is_empty()
}

/// A task finished well. If the user chose so, send what it prepared.
/// `published`: whether its pull request was opened, if it was to be.
pub async fn auto_send(e: &Arc<Engine>, id: &str, published: bool) {
    let Ok(r) = e.get_run(id) else { return };
    // A task the user carried on with gets here again when it finishes.
    if r.active() || !sends_itself(&r) {
        return;
    }
    let going = unattended(&r);
    for p in &going {
        let hold = if e.paused() {
            Some("Not sent by itself, because Tota is paused.")
        } else if !published {
            Some("Not sent by itself, because the pull request was not opened. Check that it still says the right thing.")
        } else if exposes_credential(e, p) {
            Some("Not sent by itself, because it looks like it contains a password or key. Take that out first.")
        } else {
            None
        };
        match hold {
            Some(why) => {
                edit(e, id, &p.id, |p| {
                    if p.state == "ready" {
                        p.error = Some(why.into());
                    }
                });
            }
            None => {
                let _ = send(e, id, &p.id, &p.title, &p.body).await;
            }
        }
    }
    let Ok(r) = e.get_run(id) else { return };
    if r.status != Status::Done {
        return;
    }
    let left = r.proposals.iter().any(|p| p.state == "ready");
    e.notify(id, match going[0].kind.as_str() {
        _ if left => attention(&r).unwrap_or("Ready to send"),
        "slack_reply" => "Reply sent",
        "pr_review" => "Review posted",
        "linear_comment" | "jira_comment" | "sentry_comment" => "Comment posted",
        _ => "Issue created",
    });
}

/// What to call a finished task that has something for the user.
pub fn attention(r: &Run) -> Option<&'static str> {
    let mut kinds: Vec<&str> = r.proposals.iter().filter(|p| p.state == "ready").map(|p| if is_issue(&p.kind) { "issue" } else { p.kind.as_str() }).collect();
    kinds.dedup();
    match kinds[..] {
        [] => (r.mode == "review" && r.report.is_some()).then_some("Review ready"),
        ["slack_reply"] => Some("Reply ready"),
        ["linear_comment" | "jira_comment" | "sentry_comment"] => Some("Comment ready"),
        ["issue"] => Some("Issue ready"),
        ["pr_review"] => Some("Review ready"),
        _ => Some("Ready to send"),
    }
}

/// For the system prompt.
pub fn guidance(r: &Run, offers: &[Offer]) -> String {
    let mut p = String::new();
    if r.mode == "review" {
        p += REVIEW_GUIDE;
        if !r.before.items.is_empty() {
            p += crate::again::GUIDE;
        }
    }
    if offers.is_empty() {
        return p;
    }
    p += "With propose you can prepare something for the user to send. It sends nothing itself. Use it when it follows from the task, not for every task, and don't repeat its text in your answer.\n";
    if offers.iter().any(|o| o.kind == "slack_reply") {
        p += "This task came from a Slack message. When you know the answer, prepare one slack_reply: short, direct, ready to send unchanged, with only what you verified.\n";
    }
    if let Some(o) = offers.iter().find(|o| matches!(o.kind, "linear_comment" | "jira_comment" | "sentry_comment")) {
        p += &format!("This task came from the issue {}. Prepare a {} only if the people following the issue need to know something, such as the cause you found or a question.\n", o.target, o.kind);
    }
    p
}

const REVIEW_GUIDE: &str = "When you are done, call submit_review once, then close with one line. Don't repeat the report in your answer. What makes it good:
- summary: what the change does and whether it is sound, in 1-3 sentences.
- walkthrough: lets a busy reviewer understand the change in under two minutes. 2-6 steps in the order it is best read, starting where the behavior starts, not file by file. Each says what changed and why it matters, in a few sentences.
- findings: only real problems you checked in the code. Say what goes wrong and when, point to the line, and give a concrete fix. Never quote the value of a key or password. No praise, no padding, no guesses. An approval without findings is a fine result.
- impact, breaking, gaps: for the person who has to decide, who may not know this code. impact is what changes for users and for other code. breaking is what could stop working for whoever depends on it, such as a caller, an API, a setting or stored data: look for who uses what was changed before you say there is nothing. gaps is what is missing, such as tests, docs or a case that is not handled, unless it is a finding already. Each point is one plain sentence, with its place in the code where that helps. At most five of each, and an empty list where there is nothing.
- verdict: changes if something must be fixed first, comment if the findings are worth a look, otherwise approve.
In later messages, submit again only if the review itself changed.
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repositories_from_remotes() {
        for (url, want) in [
            ("https://github.com/acme/app.git\n", Some("acme/app")),
            ("git@github.com:acme/app.git", Some("acme/app")),
            ("ssh://git@github.com:22/acme/app", Some("acme/app")),
            ("https://me:pass@github.com/acme/app/", Some("acme/app")),
            ("git@github-work:acme/app.git", Some("acme/app")),
            ("https://github.acme.dev/acme/app", Some("github.acme.dev/acme/app")),
            ("https://gitlab.com/github/app", None),
            ("/srv/github/app.git", None),
            ("", None),
        ] {
            assert_eq!(github_repo(url).as_deref(), want, "{url}");
        }
    }

    #[test]
    fn reports_are_clamped() {
        let find = |severity: &str, title: &str| json!({ "severity": severity, "title": title, "file": "./src/a`.rs", "line": 0, "detail": "d", "fix": "f" });
        let mut findings: Vec<Value> = (0..40).map(|i| find("nit", &format!("n{i}"))).collect();
        findings.extend([find("Blocker", "odd"), find("CRITICAL", "two\nlines"), json!({}), json!("junk")]);
        let steps: Vec<Value> = (0..20).map(|_| json!({ "title": "s", "text": "é".repeat(5000), "files": ["a", 3, ""] })).collect();
        let r = parse_report(&json!({ "verdict": "ship it", "summary": " ok ", "walkthrough": steps, "findings": findings })).unwrap();
        assert_eq!((r.verdict.as_str(), r.summary.as_str()), ("comment", "ok"));
        assert_eq!((r.walkthrough.len(), r.walkthrough[0].text.chars().count(), &r.walkthrough[0].files[..]), (MAX_STEPS, 3001, &["a".to_string()][..]));
        assert_eq!(r.findings.len(), MAX_FINDINGS);
        let first = &r.findings[0];
        assert_eq!((first.severity.as_str(), first.title.as_str(), first.file.as_str(), first.line), ("critical", "two lines", "src/a.rs", None));
        assert_eq!((r.findings[1].severity.as_str(), r.findings[1].title.as_str()), ("warning", "odd"));
        assert!(parse_report(&json!({ "verdict": "approve" })).is_err());
    }

    #[test]
    fn reviews_read_well() {
        let f = |severity: &str, title: &str, file: &str, line, detail: &str, fix: &str| Finding { severity: severity.into(), title: title.into(), file: file.into(), line, detail: detail.into(), fix: fix.into() };
        let mut r = Report { verdict: "changes".into(), summary: "Adds a cache.".into(), walkthrough: vec![WalkStep { title: "Hidden".into(), ..Default::default() }], ..Default::default() };
        assert_eq!(render(&r), "Adds a cache.");
        r.findings = vec![
            f("critical", "Race", "src/a.rs", Some(4), "Two writers.\n\n```\nx\n```", "Lock it."),
            f("nit", "Name", "", None, "", ""),
        ];
        assert_eq!(
            render(&r),
            "Adds a cache.\n\n### Critical\n\n- **Race** (`src/a.rs:4`)\n\n  Two writers.\n\n  ```\n  x\n  ```\n\n  **Fix:** Lock it.\n\n### Nits\n\n- **Name**"
        );
        r.findings = (0..30).map(|_| f("warning", "Long", "a", None, &"x".repeat(2000), "")).collect();
        let long = render(&r);
        assert!(long.chars().count() < MAX_REVIEW + 100 && long.ends_with("did not fit here."), "{}", long.len());
    }

    #[test]
    fn a_report_says_what_it_means_for_others() {
        let r = parse_report(&json!({ "summary": "s", "impact": [{ "text": "Carts can\nbe saved.", "file": "./a.rs", "line": 3 }, {}], "breaking": [], "gaps": [{}] })).unwrap();
        assert_eq!(r.impact, Some(vec![Point { text: "Carts can be saved.".into(), file: "a.rs".into(), line: Some(3) }]));
        // None at all is something else than not being told.
        assert_eq!((r.breaking, r.gaps), (Some(vec![]), None));
        let many = parse_report(&json!({ "summary": "s", "gaps": vec![json!({ "text": "x".repeat(900) }); 20] })).unwrap().gaps.unwrap();
        assert_eq!((many.len(), many[0].text.chars().count()), (MAX_POINTS, 401));
        // A report from before this still opens.
        let old: Report = serde_json::from_value(json!({ "verdict": "approve", "summary": "s", "walkthrough": [], "findings": [] })).unwrap();
        assert!(old.impact.is_none() && old.breaking.is_none() && old.gaps.is_none() && old.earlier.is_empty());
    }

    #[test]
    fn a_second_review_says_what_became_of_the_first() {
        let i = |kind: &str, title: &str, state: &str, url: &str| Earlier { kind: kind.into(), title: title.into(), file: "a.rs".into(), line: Some(2), by: "lena".into(), url: url.into(), state: state.into(), proof: "Seen.".into(), ..Default::default() };
        let point = |t: &str| Some(vec![Point { text: t.into(), ..Default::default() }]);
        let r = Report {
            summary: "Better.".into(),
            earlier: vec![i("comment", "@all look", "open", "https://x/1"), i("finding", "Race", "fixed", ""), i("comment", "Name", "gone", "")],
            findings: vec![Finding { severity: "nit".into(), title: "New".into(), ..Default::default() }],
            impact: point("Not for here"),
            breaking: point("Old carts"),
            gaps: Some(vec![]),
            ..Default::default()
        };
        assert_eq!(
            render(&r),
            "Better.\n\n### Still open\n\n- [Comment by lena](https://x/1) (`a.rs:2`): Seen.\n\n### Nits\n\n- **New**\n\n### Breaking changes\n\n- Old carts\n\n### Fixed since\n\n- **Race** (`a.rs:2`): Seen.\n\n### No longer applies\n\n- Comment by lena (`a.rs:2`): Seen."
        );
    }

    #[test]
    fn replies_cannot_alert_a_channel() {
        let offers = [Offer { kind: "slack_reply", target: "#eng".into() }];
        let p = prepare(&offers, &json!({ "kind": "slack_reply", "title": "no", "body": "<!channel> hi <!here|here>" })).unwrap();
        assert_eq!((p.body.as_str(), p.title.as_str()), ("channel hi <here|here>", ""));
        assert!(prepare(&offers, &json!({ "kind": "linear_comment", "body": "x" })).unwrap_err().contains("did not come from a Linear issue"));
    }
}
