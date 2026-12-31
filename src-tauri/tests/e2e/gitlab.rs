//! GitLab, played by a small fake. The answers have the shapes gitlab.com gives.

use super::proposals::tools;
use super::*;
use tota_lib::pr::{self, LineComment, ReviewPost};
use tota_lib::store::Level;
use tota_lib::{desk, gitlab, integrations, proposals as send};

#[derive(Default)]
struct Fake {
    /// The merge request the user is asked to review, and the one Tota opens.
    sha: String,
    opened: Option<Value>,
    opened_sha: String,
    pipeline: Value,
    approved: bool,
    calls: Vec<(String, Value)>,
    drafts: Vec<(u64, Value)>,
    refuse: Option<&'static str>,
    /// Someone pushes this right after the next change of title.
    push_next: Option<String>,
}

static FAKE: Mutex<Option<Fake>> = Mutex::new(None);
const JSON: &str = "application/json";
const PROJECT: &str = "v4/projects/acme%2Fweb%2Fshop/";

pub fn service(path: &str, head: &str, body: &Value) -> Option<(u16, &'static str, String)> {
    let rest = path.strip_prefix("/gitlab/api/")?;
    let method = head.split_whitespace().next().unwrap();
    let ok = |v: Value| Some((200, JSON, v.to_string()));
    let token = head.lines().find_map(|l| l.to_lowercase().starts_with("authorization:").then(|| l.rsplit(' ').next().unwrap().to_string())).unwrap_or_default();
    match (rest, token.as_str()) {
        ("v4/personal_access_tokens/self", "readonly") => return ok(json!({ "scopes": ["read_api"] })),
        ("v4/personal_access_tokens/self", _) => return ok(json!({ "scopes": ["api"] })),
        (_, "good" | "readonly") => {}
        _ => return Some((401, JSON, json!({ "message": "401 Unauthorized" }).to_string())),
    }
    let mut lock = FAKE.lock().unwrap();
    let f = lock.get_or_insert_default();
    if method != "GET" && rest != "graphql" {
        f.calls.push((format!("{method} {}", rest.trim_start_matches(PROJECT)), body.clone()));
    }
    let person = |name: &str| json!({ "username": name });
    if rest == "v4/user" {
        return ok(person("me"));
    }
    if rest == "graphql" {
        assert_eq!(body["variables"]["path"], "acme/web/shop");
        let list = |iid: &str, author: &str, state: &str| json!({ "iid": iid, "title": format!("Change {iid}"), "description": "Adds a line", "draft": false, "updatedAt": "2026-01-02T10:00:00Z", "sourceBranch": "feat",
            "diffHeadSha": f.sha, "author": person(author), "headPipeline": { "status": "SUCCESS" }, "diffStatsSummary": { "additions": 2, "deletions": 1 }, "sourceProjectId": 1, "targetProjectId": 1,
            "detailedMergeStatus": "NOT_APPROVED", "approvedBy": { "nodes": [] }, "reviewers": { "nodes": [{ "username": "me", "mergeRequestInteraction": { "reviewState": state } }] },
            "discussions": { "nodes": [{ "id": "gid://gitlab/Discussion/d1", "resolvable": true, "resolved": false, "notes": { "nodes": [{ "id": "n1", "body": "Rename it", "createdAt": "2026-01-02T09:00:00Z", "system": false, "author": { "username": "lena", "bot": false }, "maxAccessLevelOfAuthor": "Maintainer", "position": { "filePath": "a.txt", "newLine": 2, "oldLine": null } }] } }] } });
        return ok(json!({ "data": { "project": {
            "all": { "nodes": [list("5", "lena", ""), list("8", "me", ""), list("7", "lena", "")] },
            "asked": { "nodes": [list("5", "lena", "UNREVIEWED"), list("6", "lena", "APPROVED")] },
            "mergeRequest": list("9", "me", ""),
            "own": { "nodes": [list("9", "me", "UNREVIEWED")] },
        } } }));
    }
    if rest == "v4/projects/1/pipelines/70/jobs?per_page=100&scope[]=failed" || rest == "v4/projects/1/pipelines/70/jobs?per_page=100" {
        return ok(json!([{ "id": 71, "name": "lint", "status": "failed", "allow_failure": true }, { "id": 72, "name": "test", "status": "failed", "allow_failure": false, "web_url": "https://gitlab.com/j/72" }]));
    }
    if rest.starts_with("v4/projects/1/pipelines/74/jobs") {
        return ok(json!([]));
    }
    if rest == "v4/projects/1/jobs/72/trace" {
        return Some((200, "text/plain", "\x1b[31massertion failed\x1b[0m: left == right".into()));
    }
    let rest = rest.strip_prefix(PROJECT)?.to_string();
    let mr = |iid: u64, sha: &str, title: &str, draft: bool, f: &Fake| json!({ "iid": iid, "title": title, "description": "Adds a line", "state": "opened", "draft": draft, "sha": sha, "author": person("lena"),
        "source_branch": "feat", "target_branch": "main", "diff_refs": { "base_sha": "b1", "start_sha": "s1", "head_sha": sha }, "head_pipeline": f.pipeline,
        "detailed_merge_status": if draft { "draft_status" } else if f.approved { "mergeable" } else { "not_approved" } });
    if let Some(why) = f.refuse.filter(|_| rest.ends_with("/draft_notes") && f.drafts.len() == 1) {
        return Some((400, JSON, json!({ "message": { "line_code": [why] } }).to_string()));
    }
    match (method, rest.as_str()) {
        ("GET", "merge_requests/5") => ok(mr(5, &f.sha, "Change 5", false, f)),
        ("GET", "merge_requests/5/diffs?per_page=100&page=1") => Some((200, "application/json\r\nx-next-page: 2", json!([{ "old_path": "a.txt", "new_path": "a.txt", "new_file": false, "renamed_file": false, "deleted_file": false, "diff": "@@ -1,2 +1,3 @@\n one\n-two\n+2\n+three\n" }]).to_string())),
        ("GET", "merge_requests/5/diffs?per_page=100&page=2") => Some((200, "application/json\r\nx-next-page: ", json!([{ "old_path": "old.txt", "new_path": "new.txt", "new_file": false, "renamed_file": true, "deleted_file": false, "diff": "" }]).to_string())),
        ("POST", "merge_requests/9/discussions/d1/notes") | ("PUT", "merge_requests/9/discussions/d1") => ok(json!({})),
        ("GET", "merge_requests/5/discussions?per_page=100&page=1") => ok(json!([{ "notes": [{ "system": false, "author": person("lena"), "body": "Is this right?", "position": { "new_path": "a.txt", "new_line": 2 }, "resolved": false }] }])),
        ("GET", "merge_requests/5/approvals" | "merge_requests/10/approvals") => ok(json!({ "approved_by": if f.approved { json!([{ "user": person("lena") }]) } else { json!([]) } })),
        ("POST", "merge_requests/5/draft_notes") => {
            let id = 100 + f.drafts.len() as u64;
            f.drafts.push((id, body.clone()));
            Some((201, JSON, json!({ "id": id }).to_string()))
        }
        ("PUT", r) if r.contains("/draft_notes/") => Some((204, JSON, String::new())),
        ("DELETE", _) => Some((204, JSON, String::new())),
        ("POST", "merge_requests/5/notes") => Some((201, JSON, json!({ "id": 1 }).to_string())),
        ("POST", "issues") => Some((201, JSON, json!({ "web_url": "https://gitlab.com/acme/web/shop/-/issues/3" }).to_string())),
        ("POST", "merge_requests") => {
            f.opened = Some(body.clone());
            Some((201, JSON, json!({ "iid": 10 }).to_string()))
        }
        ("POST", "uploads") => ok(json!({ "url": format!("/uploads/{}/picture.png", f.calls.iter().filter(|(c, _)| c == "POST uploads").count()) })),
        ("PUT", "merge_requests/10") => {
            if body["description"].is_string() {
                return ok(json!({}));
            }
            f.opened.as_mut().unwrap()["title"] = body["title"].clone();
            if let Some(sha) = f.push_next.take() {
                f.opened_sha = sha;
            }
            ok(json!({}))
        }
        ("GET", "merge_requests/10") => {
            let title = f.opened.as_ref()?["title"].as_str()?.to_string();
            ok(mr(10, &f.opened_sha, &title, title.starts_with("Draft:"), f))
        }
        ("PUT", "merge_requests/10/merge") => ok(json!({ "state": "merged" })),
        ("GET", r) if r.starts_with("repository/files/src%2Fa%20b.txt/raw?ref=") => Some((200, "text/plain", "whole file".into())),
        _ => Some((404, JSON, json!({ "message": "404 Not found" }).to_string())),
    }
}

fn fake<R>(f: impl FnOnce(&mut Fake) -> R) -> R {
    f(FAKE.lock().unwrap().get_or_insert_default())
}

fn sent(what: &str) -> Vec<Value> {
    fake(|f| f.calls.iter().filter(|(c, _)| c == what).map(|(_, b)| b.clone()).collect())
}

#[tokio::test(flavor = "multi_thread")]
async fn merge_requests_work_like_pull_requests() {
    let Some(t) = setup("gitlab") else { return };
    let e = &t.engine;
    assert!(gitlab::check("gitlab.com", "bad").await.unwrap_err().contains("did not accept"));
    assert!(gitlab::check("", "readonly").await.unwrap_err().contains("`api` scope"));
    let login = gitlab::check("", " good ").await.unwrap();
    assert_eq!((login.host.as_str(), login.user.as_str()), ("gitlab.com", "me"));

    // `origin` is on GitLab. What goes over ssh ends up in a folder instead.
    let bare = t.repo.parent().unwrap().join("bare.git").display().to_string().replace('\\', "/");
    let ssh = t.repo.parent().unwrap().join("ssh.sh");
    std::fs::write(&ssh, format!("for a in \"$@\"; do last=$a; done\nexec git \"$(echo \"$last\" | cut -d' ' -f1 | sed s/^git-//)\" '{bare}'\n")).unwrap();
    sh(&t.repo, &format!("git clone -q --bare . '{bare}' && git remote add origin git@gitlab.com:acme/web/shop.git && git config core.sshCommand \"sh '{}'\"", ssh.display().to_string().replace('\\', "/")));
    let sha = "a".repeat(40);
    fake(|f| {
        f.sha = sha.clone();
        f.pipeline = json!({ "id": 70, "project_id": 1, "status": "success", "sha": sha });
    });
    let ws = tota_lib::git::inspect(&t.repo.display().to_string()).await.path;
    let cwd = std::path::Path::new(&ws);
    let url = "https://gitlab.com/acme/web/shop/-/merge_requests/5";
    assert!(pr::view(e, url, cwd).await.unwrap_err().contains("not connected"));
    e.update_secrets(|s| s.gitlab = login).unwrap();
    assert!(pr::view(e, "https://evil.com/acme/shop/-/merge_requests/5", cwd).await.unwrap_err().contains("another GitLab"));

    // Today: one to review, and an own one somebody commented on.
    let mut c = e.config();
    c.recent_workspaces = vec![ws.clone()];
    c.desk.on = true;
    (c.desk.reviews, c.desk.own_prs) = (Level::Off, Level::Off);
    c.workspaces.entry(ws.clone()).or_default().auto_merge = true;
    e.save_config(c).unwrap();
    desk::refresh(e).await;
    let d = desk::current(e);
    // The fake Linear is shared with tests that run at the same time.
    let seen: Vec<_> = d.items.iter().filter(|i| i.source.kind == "gitlab").map(|i| (i.kind.as_str(), i.source.kind.as_str(), i.source.label.as_str(), i.comments, i.url.as_str())).collect();
    assert_eq!(seen.len(), 2, "{d:#?}");
    assert!(seen.contains(&("review", "gitlab", "MR !5", 0, url)) && seen.contains(&("pr", "gitlab", "MR !9", 1, "https://gitlab.com/acme/web/shop/-/merge_requests/9")), "{seen:?}");
    let feed = integrations::inbox(e, &ws).await.gitlab;
    assert_eq!((feed.account.as_str(), feed.items.len()), ("me", 3));
    // Everyone else is the team, also in what is only there to look at.
    assert_eq!(d.open.iter().map(|i| (i.source.id.as_str(), i.team)).collect::<std::collections::BTreeSet<_>>(), [("7", true), ("8", false)].into());

    // What reviewers wait for, and answering them.
    let mine = "https://gitlab.com/acme/web/shop/-/merge_requests/9";
    let talks = integrations::talks(e, mine, &[], cwd).await.unwrap();
    assert_eq!(talks.iter().map(|t| (t.id.as_str(), t.last.as_str(), t.place.as_str(), t.text.as_str())).collect::<Vec<_>>(), [("d1", "n1", "a.txt:2", "lena: Rename it")]);
    integrations::answer(e, mine, &talks[0], "Renamed", cwd).await.unwrap();
    let calls = std::mem::take(&mut FAKE.lock().unwrap().as_mut().unwrap().calls);
    assert_eq!(calls, [("POST merge_requests/9/discussions/d1/notes".to_string(), json!({ "body": "Renamed" }))]);

    // Reading it: every page of files, and one file.
    let v = pr::view(e, url, cwd).await.unwrap();
    assert_eq!(v.files.iter().map(|f| (f.path.as_str(), f.status.as_str(), f.additions, f.deletions)).collect::<Vec<_>>(), [("a.txt", "M", 2, 1), ("new.txt", "R", 0, 0)]);
    assert_eq!(v.diff, "diff --git a/a.txt b/a.txt\n@@ -1,2 +1,3 @@\n one\n-two\n+2\n+three\ndiff --git a/new.txt b/new.txt\nrename from old.txt\n");
    assert_eq!(pr::file(e, url, &sha, "src/a b.txt", cwd).await.unwrap(), "whole file");

    // Comments go out together, or not at all.
    let line = |line, side: &str| LineComment { path: "a.txt".into(), line, side: side.into(), body: "Why?".into() };
    let post = |comments, sha: &str| ReviewPost { workspace: ws.clone(), url: url.into(), sha: sha.into(), body: "Looks fine".into(), comments, ..Default::default() };
    assert!(send::post_review(e, post(vec![line(2, "RIGHT")], &"c".repeat(40))).await.unwrap_err().contains("has changed"));
    assert!(send::post_review(e, post(vec![line(40, "RIGHT")], &sha)).await.unwrap_err().contains("Nothing was posted"));
    assert!(sent("POST merge_requests/5/draft_notes").is_empty());
    fake(|f| f.refuse = Some("can't be blank"));
    assert!(send::post_review(e, post(vec![line(2, "RIGHT")], &sha)).await.unwrap_err().contains("line_code can't be blank Nothing was posted"));
    assert_eq!((sent("DELETE merge_requests/5/draft_notes/100").len(), sent("PUT merge_requests/5/draft_notes/100/publish").len()), (1, 0));
    fake(|f| (f.refuse, f.drafts) = (None, vec![]));
    assert_eq!(send::post_review(e, post(vec![line(1, "RIGHT"), line(2, "LEFT")], &sha)).await.unwrap(), url);
    let drafts = fake(|f| f.drafts.clone());
    assert_eq!((drafts[0].1["note"].as_str(), &drafts[0].1["position"]), (Some("Looks fine"), &Value::Null));
    let at = &drafts[1].1["position"];
    assert_eq!((&at["old_line"], &at["new_line"], &at["head_sha"], &at["base_sha"]), (&json!(1), &json!(1), &json!(sha), &json!("b1")));
    assert_eq!((&drafts[2].1["position"]["old_line"], &drafts[2].1["position"]["new_line"]), (&json!(2), &Value::Null));
    assert_eq!(sent("PUT merge_requests/5/draft_notes/102/publish").len(), 1);

    // The agent reads it through Tota, which has the token.
    let review = tools(&[
        ("pr_read", json!({ "number": 5, "part": "description" })),
        ("pr_read", json!({ "number": 5, "part": "diff" })),
        ("pr_read", json!({ "number": 5, "part": "checks" })),
        ("submit_review", json!({ "verdict": "approve", "summary": "Fine.", "walkthrough": [], "findings": [], "impact": [], "breaking": [], "gaps": [], "earlier": [{ "id": "c1", "state": "open", "proof": "It has the old name." }] })),
        ("propose", json!({ "kind": "gitlab_issue", "title": "Later", "body": "Do more" })),
    ]);
    let source = d.items.iter().find(|i| i.kind == "review").unwrap().source.clone();
    let id = t.start_with(&review, "review", |q| q.source = Some(source)).await;
    let r = t.done(&id).await;
    let read: Vec<&str> = r.messages.iter().filter(|m| m.tool.as_deref() == Some("pr_read")).filter_map(|m| m.output.as_deref()).collect();
    assert!(read[0].contains("Is this right?") && read[1].contains("+three") && read[2].contains("test\tfailed"), "{r:#?}");
    assert_eq!(r.reviewed_sha.as_deref(), Some(sha.as_str()));
    // An open thread is gone through, and stays as it is.
    let said = &r.report.as_ref().unwrap().earlier[0];
    assert_eq!((said.title.as_str(), said.by.as_str(), said.url.as_str(), said.state.as_str(), said.line), ("Rename it", "lena", format!("{url}#note_n1").as_str(), "open", Some(2)));
    let changed = fake(|f| f.calls.iter().filter(|(c, _)| c.contains("discussions")).count());
    assert_eq!(changed, 0, "nothing is answered or resolved");
    let kinds: Vec<_> = r.proposals.iter().map(|p| (p.kind.as_str(), p.target.as_str())).collect();
    assert_eq!(kinds, [("pr_review", "MR !5"), ("gitlab_issue", "acme/web/shop")]);
    for p in &r.proposals {
        send::send(e, &id, &p.id, &p.title, &p.body).await.unwrap();
    }
    assert_eq!((sent("POST merge_requests/5/notes").len(), sent("POST issues")[0]["title"].as_str()), (1, Some("Later")));

    // A task of its own: open it, read why the pipeline fails, and merge what was pushed.
    let id = t.start(&tools(&[("write", json!({ "path": "x.txt", "content": "x" }))]), "code").await;
    t.done(&id).await;
    let tree = e.changes(&id, false).await.unwrap().tree;
    let pictures = took_pictures(&t, &id, &["Cart", "Paid"]);
    let (pr, warning) = e.publish(PublishRequest { run_id: id.clone(), tree, title: "Add x".into(), body: "Why".into(), draft: true, pictures, ..Default::default() }).await.unwrap();
    assert_eq!(warning, None);
    assert_eq!(pr.url, "https://gitlab.com/acme/web/shop/-/merge_requests/10");
    let opened = sent("POST merge_requests")[0].clone();
    assert_eq!(opened["description"], "Why");
    assert_eq!(sent("PUT merge_requests/10")[0]["description"], "Why\n\n**What it looks like**\n\n_Cart_\n\n![Cart](/uploads/1/picture.png)\n\n_Paid_\n\n![Paid](/uploads/2/picture.png)");
    let r = e.get_run(&id).unwrap();
    let pushed = r.published_sha.clone().unwrap();
    assert_eq!((opened["title"].as_str(), opened["target_branch"].as_str(), opened["source_branch"].as_str()), (Some("Draft: Add x"), Some("main"), r.branch.as_deref()));
    sh(&t.repo, &format!("git --git-dir '{bare}' cat-file -e {pushed}"));
    let status = async || integrations::pr_status(e, &pr.url, cwd).await.unwrap();
    // The pipeline is still about the commit before.
    fake(|f| f.opened_sha = pushed.clone());
    assert_eq!((status().await.checks.as_str(), status().await.review.as_str()), ("pending", ""));
    fake(|f| f.pipeline = json!({ "id": 70, "project_id": 1, "status": "failed", "sha": pushed }));
    assert_eq!(status().await.checks, "fail");
    let integrations::Checks::Failed(log) = integrations::failed_checks(e, &pr.url, &pushed, cwd).await.unwrap() else { panic!() };
    assert_eq!(log.trim(), "## test failed\nassertion failed: left == right");
    assert!(matches!(integrations::failed_checks(e, &pr.url, &"d".repeat(40), cwd).await.unwrap(), integrations::Checks::Moved));
    fake(|f| f.pipeline = json!({ "id": 74, "project_id": 1, "status": "canceled", "sha": pushed }));
    let integrations::Checks::Failed(log) = integrations::failed_checks(e, &pr.url, &pushed, cwd).await.unwrap() else { panic!() };
    assert!(log.contains("canceled"), "{log}");
    fake(|f| f.pipeline = json!({ "id": 70, "project_id": 1, "status": "success", "sha": pushed }));
    assert!(integrations::merge(e, &pr, &"d".repeat(40), cwd).await.unwrap_err().contains("another commit"));
    assert!(integrations::merge(e, &pr, &pushed, cwd).await.unwrap_err().contains("not approved"));
    assert!(status().await.is_draft, "what could not be merged is a draft again");
    fake(|f| (f.approved, f.push_next) = (true, Some("e".repeat(40))));
    assert!(integrations::merge(e, &pr, &pushed, cwd).await.unwrap_err().contains("another commit"));
    fake(|f| f.opened_sha = pushed.clone());
    assert_eq!((status().await.review.as_str(), status().await.is_draft), ("APPROVED", true));
    integrations::merge(e, &pr, &pushed, cwd).await.unwrap();
    assert_eq!(sent("PUT merge_requests/10/merge"), [json!({ "sha": pushed })]);
    let titles: Vec<_> = sent("PUT merge_requests/10").iter().filter_map(|b| b["title"].as_str().map(String::from)).collect();
    assert_eq!(titles, ["Add x", "Draft: Add x", "Add x", "Draft: Add x", "Add x"]);
}
