//! Pull requests as GitHub or GitLab has them: what changed, and files at their commit.
//! Read through the GitHub CLI or GitLab's API, so nothing is fetched into the user's repository.

use crate::engine::Engine;
use crate::git::FileChange;
use crate::gitlab;
use crate::util::{run_env, run_input};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

/// More than this is not readable, and slows the window down.
pub(crate) const MAX_DIFF: usize = 4_000_000;
const MAX_FILE: usize = 2_000_000;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrView {
    pub url: String,
    pub number: u64,
    pub title: String,
    pub body: String,
    pub author: String,
    /// OPEN | MERGED | CLOSED
    pub state: String,
    pub is_draft: bool,
    pub base: String,
    pub branch: String,
    /// The commit the changes below belong to.
    pub head: String,
    pub files: Vec<FileChange>,
    /// Like git's own, with the files in the same order.
    pub diff: String,
}

/// Something the user wrote about a line.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineComment {
    pub path: String,
    pub line: u64,
    /// RIGHT is the file after the change, LEFT is before it.
    pub side: String,
    pub body: String,
}

/// A review the user wrote, as one post.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReviewPost {
    pub workspace: String,
    pub url: String,
    /// The commit whose changes the user was reading.
    pub sha: String,
    pub body: String,
    pub comments: Vec<LineComment>,
    /// The task that reviewed it, and the draft this post replaces.
    pub run: Option<String>,
    pub proposal: Option<String>,
}

#[derive(Debug, PartialEq)]
pub struct Place {
    pub host: String,
    pub repo: String,
    pub number: u64,
}

/// Where a pull request's address points, if it is one.
pub fn place(url: &str) -> Result<Place, String> {
    let bad = || "That is not a pull request on GitHub.".to_string();
    let mut parts = url.strip_prefix("https://").ok_or_else(bad)?.split('/');
    let (Some(host), Some(owner), Some(name), Some("pull"), Some(n)) = (parts.next(), parts.next(), parts.next(), parts.next(), parts.next()) else {
        return Err(bad());
    };
    let plain = |s: &str| !s.is_empty() && !s.starts_with(['.', '-']) && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    let number = n.split(['?', '#']).next().and_then(|n| n.parse().ok()).ok_or_else(bad)?;
    if ![host, owner, name].into_iter().all(plain) {
        return Err(bad());
    }
    Ok(Place { host: host.into(), repo: format!("{owner}/{name}"), number })
}

fn is_sha(s: &str) -> bool {
    matches!(s.len(), 40 | 64) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

async fn api(at: &Place, args: &[&str], cwd: &Path) -> Result<String, String> {
    let mut all = vec!["api"];
    all.extend(args);
    if at.host != "github.com" {
        all.extend(["--hostname", &at.host]);
    }
    run_env("gh", &all, cwd, &[], 45).await.map_err(|e| {
        let e = e.trim_start_matches("gh: ");
        if e.contains("HTTP 404") { "GitHub could not find it. It may be deleted, or your account can’t see it.".into() } else { e.to_string() }
    })
}

/// A pull request and everything it changes.
pub async fn view(e: &Engine, url: &str, cwd: &Path) -> Result<PrView, String> {
    if let Some(mr) = gitlab::at(e, url)? {
        return mr.view().await;
    }
    let at = place(url)?;
    let path = format!("repos/{}/pulls/{}", at.repo, at.number);
    let list = format!("{path}/files?per_page=100");
    let about = [path.as_str()];
    let files = ["--paginate", &list, "--jq", ".[]"];
    let (about, files) = tokio::join!(api(&at, &about, cwd), api(&at, &files, cwd));
    let v: Value = serde_json::from_str(&about?).map_err(|_| "GitHub's answer could not be read.")?;
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut out = PrView {
        url: url.into(),
        number: at.number,
        title: text(&v["title"]),
        body: text(&v["body"]),
        author: text(&v["user"]["login"]),
        state: if v["merged"] == true { "MERGED".into() } else { text(&v["state"]).to_uppercase() },
        is_draft: v["draft"] == true,
        base: text(&v["base"]["ref"]),
        branch: text(&v["head"]["ref"]),
        head: text(&v["head"]["sha"]),
        ..Default::default()
    };
    read_files(&mut out, &files?)?;
    Ok(out)
}

/// The review threads and reviews of a pull request on GitHub, all pages of them.
pub(crate) async fn threads(url: &str, cwd: &Path) -> Result<Value, String> {
    let at = place(url)?;
    let (owner, name) = at.repo.split_once('/').unwrap_or_default();
    let who = "id url body createdAt authorAssociation author { login __typename }";
    let query = format!(
        "query=query($owner: String!, $name: String!, $number: Int!, $endCursor: String) {{ repository(owner: $owner, name: $name) {{ pullRequest(number: $number) {{ latestReviews(first: 50) {{ nodes {{ {who} state }} }} \
reviewThreads(first: 50, after: $endCursor) {{ nodes {{ id isResolved path line comments(first: 50) {{ nodes {{ {who} }} }} }} pageInfo {{ hasNextPage endCursor }} }} }} }} }}"
    );
    let (owner, name, number) = (format!("owner={owner}"), format!("name={name}"), format!("number={}", at.number));
    let raw = api(&at, &["graphql", "--paginate", "-f", &query, "-f", &owner, "-f", &name, "-F", &number], cwd).await?;
    let bad = || "GitHub's answer could not be read.".to_string();
    // One JSON document for each page.
    let mut all: Option<Value> = None;
    for page in serde_json::Deserializer::from_str(&raw).into_iter::<Value>() {
        let mut pr = page.map_err(|_| bad())?["data"]["repository"]["pullRequest"].take();
        if !pr["reviewThreads"]["nodes"].is_array() {
            return Err(bad());
        }
        match &mut all {
            None => all = Some(pr),
            Some(all) => {
                let more = pr["reviewThreads"]["nodes"].as_array_mut().map(std::mem::take).unwrap_or_default();
                all["reviewThreads"]["nodes"].as_array_mut().ok_or_else(bad)?.extend(more);
            }
        }
    }
    all.ok_or_else(bad)
}

/// GitHub gives one JSON object per line and file.
fn read_files(out: &mut PrView, raw: &str) -> Result<(), String> {
    for line in raw.lines().filter(|l| !l.trim().is_empty()) {
        let f: Value = serde_json::from_str(line).map_err(|_| "GitHub's list of files could not be read.")?;
        let path = f["filename"].as_str().unwrap_or("").to_string();
        let status = match f["status"].as_str().unwrap_or("") {
            "added" | "copied" => "A",
            "removed" => "D",
            "renamed" => "R",
            _ => "M",
        };
        // Someone may push between the two questions. The list says which commit it is about.
        if let Some(sha) = f["contents_url"].as_str().and_then(|u| u.rsplit_once("?ref=")).map(|(_, s)| s).filter(|s| is_sha(s)) {
            out.head = sha.into();
        }
        out.diff.push_str(&format!("diff --git a/{path} b/{path}\n"));
        if let Some(old) = f["previous_filename"].as_str() {
            out.diff.push_str(&format!("rename from {old}\n"));
        }
        let (additions, deletions) = (f["additions"].as_u64().unwrap_or(0), f["deletions"].as_u64().unwrap_or(0));
        match f["patch"].as_str() {
            Some(p) if out.diff.len() + p.len() <= MAX_DIFF => {
                out.diff.push_str(p);
                out.diff.push('\n');
            }
            None if status == "R" && additions + deletions == 0 => {}
            _ => out.diff.push_str("Binary files, or changes too large to show here\n"),
        }
        out.files.push(FileChange { path, status: status.into(), additions, deletions });
    }
    Ok(())
}

/// Post a review with comments on lines. Always a comment: approving stays on GitHub or GitLab.
pub async fn post(e: &Engine, req: &ReviewPost, cwd: &Path) -> Result<String, String> {
    let mr = gitlab::at(e, &req.url)?;
    if !is_sha(&req.sha) {
        return Err("Refresh the changes first.".into());
    }
    if req.comments.iter().any(|c| c.body.trim().is_empty() || c.line == 0 || !matches!(c.side.as_str(), "LEFT" | "RIGHT")) {
        return Err("One of the comments is empty.".into());
    }
    if let Some(mr) = mr {
        return mr.post(req).await;
    }
    let at = place(&req.url)?;
    let comments: Vec<Value> = req.comments.iter().map(|c| json!({ "path": c.path, "line": c.line, "side": c.side, "body": c.body.trim() })).collect();
    let review = json!({ "commit_id": req.sha, "event": "COMMENT", "body": req.body.trim(), "comments": comments }).to_string();
    let path = format!("repos/{}/pulls/{}/reviews", at.repo, at.number);
    let mut args = vec!["api", "--method", "POST", &path, "--input", "-"];
    if at.host != "github.com" {
        args.extend(["--hostname", &at.host]);
    }
    let raw = run_input("gh", &args, cwd, &[], 45, Some(&review)).await.map_err(|e| {
        if e.contains("HTTP 422") {
            "GitHub did not accept the review. A comment may be on a line that is no longer part of the change. Nothing was posted. Refresh and try again.".to_string()
        } else {
            e.trim_start_matches("gh: ").to_string()
        }
    })?;
    let v: Value = serde_json::from_str(&raw).unwrap_or_default();
    Ok(v["html_url"].as_str().filter(|u| u.starts_with("https://")).unwrap_or(&req.url).into())
}

/// A file as it is at one commit of the pull request.
pub async fn file(e: &Engine, url: &str, sha: &str, path: &str, cwd: &Path) -> Result<String, String> {
    if !is_sha(sha) {
        return Err("That is not a commit.".into());
    }
    if path.split('/').any(|p| matches!(p, "" | "." | "..")) {
        return Err("That is not a file in the project.".into());
    }
    if let Some(mr) = gitlab::at(e, url)? {
        return readable(mr.file(sha, path).await?);
    }
    let at = place(url)?;
    let place = format!("repos/{}/contents/{}?ref={sha}", at.repo, encode(path));
    readable(api(&at, &["-H", "Accept: application/vnd.github.raw", &place], cwd).await?)
}

/// Text that makes sense to show.
pub fn readable(text: String) -> Result<String, String> {
    if text.len() > MAX_FILE {
        return Err("This file is too large to show here.".into());
    }
    if text.contains('\0') {
        return Err("This is not a text file.".into());
    }
    Ok(text)
}

fn encode(path: &str) -> String {
    path.bytes().map(|b| if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pull_requests() {
        assert_eq!(place("https://github.com/acme/my.app/pull/7/files#diff").unwrap(), Place { host: "github.com".into(), repo: "acme/my.app".into(), number: 7 });
        assert_eq!(place("https://git.acme.dev/a/b/pull/12?x=1").unwrap().number, 12);
        for bad in ["", "http://github.com/a/b/pull/1", "https://github.com/a/b/issues/1", "https://github.com/a/b/pull/x", "https://github.com/../b/pull/1", "https://github.com/a b/c/pull/1", "https://-h/a/b/pull/1"] {
            assert!(place(bad).is_err(), "{bad}");
        }
        assert_eq!(encode("src/a b/ü#1?.ts"), "src/a%20b/%C3%BC%231%3F.ts");
    }

    #[test]
    fn files_keep_their_order_and_commit() {
        let sha = "a".repeat(40);
        let mut v = PrView { head: "old".into(), ..Default::default() };
        let line = |v: Value| v.to_string();
        let raw = [
            line(serde_json::json!({ "filename": "a.ts", "status": "modified", "additions": 1, "deletions": 0, "patch": "@@ -1 +1,2 @@\n a\n+b", "contents_url": format!("https://api.github.com/x?ref={sha}") })),
            line(serde_json::json!({ "filename": "new.ts", "previous_filename": "old.ts", "status": "renamed", "additions": 0, "deletions": 0 })),
            line(serde_json::json!({ "filename": "logo.png", "status": "added", "additions": 0, "deletions": 0 })),
            line(serde_json::json!({ "filename": "big.sql", "status": "removed", "additions": 0, "deletions": 9, "patch": "x".repeat(MAX_DIFF) })),
        ];
        read_files(&mut v, &raw.join("\n")).unwrap();
        assert_eq!(v.files.iter().map(|f| f.status.as_str()).collect::<String>(), "MRAD");
        assert_eq!(v.diff.matches("diff --git ").count(), 4);
        assert_eq!(v.diff.matches("Binary files").count(), 2);
        assert_eq!(v.head, sha);
        assert!(read_files(&mut v, "oops").is_err());
    }
}
