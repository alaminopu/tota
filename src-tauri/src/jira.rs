//! Jira Cloud: issues to work on, comments and new issues.
//!
//! Jira writes text as a tree of nodes (ADF), so it is turned into Markdown for
//! the agent and back again.

use serde_json::{Value, json};

use crate::engine::Engine;
use crate::integrations::{Issue, NewIssue, client, emulated, net_error, text};
use crate::store::JiraLogin;

const REJECTED: &str = "Jira did not accept the email or token. Tokens expire after a year at most. Create a new one and connect again.";

fn site_url(site: &str) -> String {
    emulated().map_or_else(|| format!("https://{site}"), |b| format!("{b}/jira"))
}

fn base(l: &JiraLogin) -> String {
    if l.cloud_id.is_empty() {
        return site_url(&l.site);
    }
    let gateway = emulated().map_or_else(|| "https://api.atlassian.com".to_string(), |b| format!("{b}/atlassian"));
    format!("{gateway}/ex/jira/{}", l.cloud_id)
}

pub fn connected(e: &Engine) -> bool {
    !e.secrets().jira.token.is_empty()
}

fn login(e: &Engine) -> Result<JiraLogin, String> {
    Some(e.secrets().jira).filter(|l| !l.token.is_empty()).ok_or_else(|| "Jira is not connected.".into())
}

/// `acme.atlassian.net` from what a person pastes. The token only ever goes there.
fn site(raw: &str) -> Result<String, String> {
    let rest = raw.trim().trim_start_matches("https://").trim_start_matches("http://");
    let host = rest.split(['/', '?', '#']).next().unwrap_or("").to_lowercase();
    let host = if host.contains('.') || host.is_empty() { host } else { format!("{host}.atlassian.net") };
    let name = host.strip_suffix(".atlassian.net").unwrap_or("");
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("Enter your Jira address, such as acme.atlassian.net. Only Jira Cloud works, not a Jira server of your own.".into());
    }
    Ok(host)
}

/// Try a login before it is saved, and find out which address its token works at.
pub async fn check(raw_site: &str, email: &str, token: &str) -> Result<JiraLogin, String> {
    let mut l = JiraLogin { site: site(raw_site)?, email: email.trim().into(), token: token.trim().into(), cloud_id: String::new() };
    if !l.email.contains('@') || l.token.is_empty() {
        return Err("Enter the email address of your Atlassian account and an API token.".into());
    }
    // One page is enough to know that the login works.
    match page(&l, MINE, None).await {
        Ok(_) => return Ok(l),
        Err(why) if why != REJECTED => return Err(why),
        Err(_) => {}
    }
    // A token limited to some permissions only works at another address, which needs the site's id.
    let res = client().get(format!("{}/_edge/tenant_info", site_url(&l.site))).send().await.map_err(|e| net_error("Jira", e))?;
    let v: Value = res.json().await.map_err(|_| "There is no Jira at that address.")?;
    l.cloud_id = text(&v["cloudId"]);
    if l.cloud_id.is_empty() || !l.cloud_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(REJECTED.into());
    }
    page(&l, MINE, None).await.map(|_| l)
}

async fn call(l: &JiraLogin, req: reqwest::RequestBuilder) -> Result<Value, String> {
    let res = req.basic_auth(&l.email, Some(&l.token)).header("Accept", "application/json").send().await.map_err(|e| net_error("Jira", e))?;
    let code = res.status().as_u16();
    let v: Value = res.json().await.unwrap_or(Value::Null);
    if (200..300).contains(&code) {
        return Ok(v);
    }
    let said: Vec<String> = v["errorMessages"]
        .as_array()
        .into_iter()
        .flatten()
        .map(text)
        .chain(v["errors"].as_object().into_iter().flatten().map(|(k, m)| format!("{k}: {}", text(m))))
        .filter(|s| !s.is_empty())
        .collect();
    Err(match code {
        401 => REJECTED.into(),
        403 => "Your Jira account or token is not allowed to do that.".into(),
        429 => "Jira is rate limiting requests. Tota will try again shortly.".into(),
        _ if !said.is_empty() => format!("Jira: {}", said.join(" ")),
        404 => "Jira could not find that.".into(),
        _ => format!("Jira answered with an error ({code})."),
    })
}

async fn get(l: &JiraLogin, path: &str) -> Result<Value, String> {
    call(l, client().get(format!("{}/rest/api/3/{path}", base(l)))).await
}

async fn post(l: &JiraLogin, path: &str, body: Value) -> Result<Value, String> {
    call(l, client().post(format!("{}/rest/api/3/{path}", base(l))).json(&body)).await
}

const MINE: &str = "assignee = currentUser() AND statusCategory != Done ORDER BY updated DESC";

/// Open issues assigned to the user, in every project.
pub async fn my_issues(e: &Engine) -> Result<Vec<Issue>, String> {
    search(&login(e)?, MINE).await
}

/// Open issues in the chosen projects, for the inbox and routines.
pub async fn issues(e: &Engine) -> Result<(String, Vec<Issue>), String> {
    let l = login(e)?;
    let cfg = e.config();
    let (chosen, tied) = (cfg.jira_projects(), cfg.jira_tied());
    let list = |keys: &[String]| match keys.iter().find(|k| !is_key(k)) {
        Some(bad) => Err(format!("{bad} is not a Jira project key. It looks like ENG.")),
        None => Ok(format!("project in ({})", keys.iter().map(|k| format!("\"{k}\"")).collect::<Vec<_>>().join(", "))),
    };
    let which = match (chosen.is_empty(), tied.is_empty()) {
        (false, _) => list(&chosen)?,
        // Everything there is would be years of issues. Projects the user named are read in full.
        (true, false) => format!("(updated >= -30d OR {})", list(&tied)?),
        (true, true) => "updated >= -30d".into(),
    };
    let all = search(&l, &format!("{which} AND statusCategory != Done ORDER BY updated DESC")).await?;
    Ok((l.site, all))
}

fn is_key(k: &str) -> bool {
    !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Nobody works through more than a thousand open issues here.
const MAX_PAGES: usize = 10;

async fn search(l: &JiraLogin, jql: &str) -> Result<Vec<Issue>, String> {
    let mut out = vec![];
    let mut next = None;
    for _ in 0..MAX_PAGES {
        let (found, more) = page(l, jql, next.as_deref()).await?;
        out.extend(found);
        if more.is_none() {
            break;
        }
        next = more;
    }
    Ok(out)
}

/// Up to a hundred issues, and where the next ones are.
async fn page(l: &JiraLogin, jql: &str, from: Option<&str>) -> Result<(Vec<Issue>, Option<String>), String> {
    let fields = ["summary", "description", "priority", "status", "labels", "assignee", "creator", "updated"];
    let mut ask = json!({ "jql": jql, "maxResults": 100, "fields": fields });
    if let Some(from) = from {
        ask["nextPageToken"] = json!(from);
    }
    let v = post(l, "search/jql", ask).await?;
    let found = v["issues"].as_array().ok_or("There is no Jira at that address.")?.iter().map(|i| issue(l, i)).collect();
    Ok((found, v["nextPageToken"].as_str().map(String::from)))
}

fn issue(l: &JiraLogin, i: &Value) -> Issue {
    let (f, key) = (&i["fields"], text(&i["key"]));
    Issue {
        id: text(&i["id"]),
        title: text(&f["summary"]),
        description: to_markdown(&f["description"]),
        url: format!("https://{}/browse/{key}", l.site),
        priority: priority(f["priority"]["name"].as_str().unwrap_or("")),
        state: text(&f["status"]["name"]),
        labels: f["labels"].as_array().into_iter().flatten().map(text).collect(),
        assignee: text(&f["assignee"]["displayName"]),
        creator: text(&f["creator"]["displayName"]),
        updated_at: iso(f["updated"].as_str().unwrap_or("")),
        identifier: key,
    }
}

/// Jira's usual names, in Linear's numbers. Anything else has none.
fn priority(name: &str) -> i64 {
    match name.to_lowercase().as_str() {
        "highest" | "blocker" | "critical" | "urgent" => 1,
        "high" | "major" => 2,
        "medium" | "normal" => 3,
        "low" | "lowest" | "minor" | "trivial" => 4,
        _ => 0,
    }
}

/// Jira leaves the colon out of the time zone.
fn iso(at: &str) -> String {
    chrono::DateTime::parse_from_str(at, "%Y-%m-%dT%H:%M:%S%.3f%z").map(|d| d.to_rfc3339()).unwrap_or_else(|_| at.into())
}

/// Comment on an issue. Returns the comment's address.
pub async fn comment(e: &Engine, id: &str, label: &str, body: &str) -> Result<String, String> {
    let l = login(e)?;
    if !is_key(id) {
        return Err("Tota no longer knows where this goes.".into());
    }
    let v = post(&l, &format!("issue/{id}/comment"), json!({ "body": from_markdown(body) })).await?;
    Ok(format!("https://{}/browse/{label}?focusedCommentId={}", l.site, text(&v["id"])))
}

/// Create an issue in the project with this key, or in the only one there is.
pub async fn create(e: &Engine, chosen: &str, title: &str, body: &str) -> Result<NewIssue, String> {
    let l = login(e)?;
    let key = if chosen.is_empty() {
        let v = get(&l, "project/search?maxResults=20").await?;
        let keys: Vec<String> = v["values"].as_array().into_iter().flatten().map(|p| text(&p["key"])).collect();
        match &keys[..] {
            [one] => one.clone(),
            [] => return Err("Your Jira account has no project to create issues in.".into()),
            many => return Err(format!("Choose which Jira project gets new issues first, in Settings under Integrations. Yours: {}.", many.iter().take(8).cloned().collect::<Vec<_>>().join(", "))),
        }
    } else {
        chosen.to_string()
    };
    if !is_key(&key) {
        return Err(format!("{key} is not a Jira project key. It looks like ENG."));
    }
    let v = get(&l, &format!("issue/createmeta/{key}/issuetypes")).await?;
    let kinds: Vec<&Value> = v["issueTypes"].as_array().or(v["values"].as_array()).into_iter().flatten().filter(|t| t["subtask"] != true).collect();
    let kind = ["Task", "Bug", "Story"].iter().find_map(|n| kinds.iter().find(|t| t["name"] == *n)).or(kinds.first()).ok_or(format!("Jira does not let you create issues in {key}."))?;
    let fields = json!({ "project": { "key": key }, "issuetype": { "id": kind["id"] }, "summary": title, "description": from_markdown(body) });
    let made = post(&l, "issue", json!({ "fields": fields })).await?;
    let identifier = text(&made["key"]);
    Ok(NewIssue { url: format!("https://{}/browse/{identifier}", l.site), identifier, team: key })
}

// ---- text ----------------------------------------------------------------

fn to_markdown(doc: &Value) -> String {
    let mut out = String::new();
    blocks(doc, "", &mut out);
    let mut lines: Vec<&str> = out.lines().map(str::trim_end).collect();
    lines.dedup_by(|a, b| a.is_empty() && b.is_empty());
    lines.join("\n").trim().to_string()
}

fn children(n: &Value) -> impl Iterator<Item = &Value> {
    n["content"].as_array().into_iter().flatten()
}

fn blocks(n: &Value, indent: &str, out: &mut String) {
    let mut line = |s: String| {
        for l in s.lines() {
            *out += &format!("{indent}{l}\n");
        }
        *out += "\n";
    };
    match n["type"].as_str().unwrap_or("") {
        "paragraph" => line(inline(n)),
        "heading" => line(format!("{} {}", "#".repeat(n["attrs"]["level"].as_u64().unwrap_or(1).clamp(1, 6) as usize), inline(n))),
        "codeBlock" => line(format!("```{}\n{}\n```", text(&n["attrs"]["language"]), inline(n))),
        "rule" => line("---".into()),
        kind @ ("bulletList" | "orderedList" | "taskList" | "decisionList") => {
            for (i, item) in children(n).enumerate() {
                let mark = match kind {
                    "orderedList" => format!("{}. ", i + n["attrs"]["order"].as_u64().unwrap_or(1) as usize),
                    "taskList" => format!("- [{}] ", if item["attrs"]["state"] == "DONE" { "x" } else { " " }),
                    _ => "- ".into(),
                };
                let mut inner = String::new();
                if children(item).any(|c| c["type"] == "text") {
                    inner = inline(item);
                } else {
                    children(item).for_each(|c| blocks(c, "", &mut inner));
                }
                for (j, l) in inner.trim().lines().filter(|l| !l.is_empty()).enumerate() {
                    *out += &format!("{indent}{}{l}\n", if j == 0 { mark.clone() } else { " ".repeat(mark.len()) });
                }
            }
            *out += "\n";
        }
        "tableRow" => {
            let cells: Vec<String> = children(n)
                .map(|c| {
                    let mut cell = String::new();
                    children(c).for_each(|b| blocks(b, "", &mut cell));
                    cell.split_whitespace().collect::<Vec<_>>().join(" ")
                })
                .collect();
            *out += &format!("{indent}| {} |\n", cells.join(" | "));
        }
        "text" | "mention" | "inlineCard" => line(inline(&json!({ "content": [n] }))),
        "blockCard" | "embedCard" => line(text(&n["attrs"]["url"])),
        "media" => line("(an attached file, not shown here)".into()),
        // Panels, quotes, tables, expanding sections and whatever Jira adds next.
        _ => children(n).for_each(|c| blocks(c, indent, out)),
    }
}

fn inline(n: &Value) -> String {
    children(n)
        .map(|c| match c["type"].as_str().unwrap_or("") {
            "text" => {
                let mut t = text(&c["text"]);
                for m in c["marks"].as_array().into_iter().flatten() {
                    t = match m["type"].as_str().unwrap_or("") {
                        "code" => format!("`{t}`"),
                        "strong" => format!("**{t}**"),
                        "link" if m["attrs"]["href"] != t.as_str() => format!("[{t}]({})", text(&m["attrs"]["href"])),
                        _ => t,
                    };
                }
                t
            }
            "hardBreak" => "\n".into(),
            "mention" | "emoji" | "status" | "date" => ["text", "shortName", "timestamp"].iter().map(|k| text(&c["attrs"][k])).find(|s| !s.is_empty()).unwrap_or_default(),
            "inlineCard" => text(&c["attrs"]["url"]),
            _ => inline(c),
        })
        .collect()
}

/// The Markdown an agent writes: paragraphs, headings, lists, code, bold and links.
fn from_markdown(md: &str) -> Value {
    let mut out: Vec<Value> = vec![];
    let mut para: Vec<&str> = vec![];
    let flush = |para: &mut Vec<&str>, out: &mut Vec<Value>| {
        let content = spans(&para.join("\n"));
        if !content.is_empty() {
            out.push(json!({ "type": "paragraph", "content": content }));
        }
        para.clear();
    };
    let lines: Vec<&str> = md.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let t = lines[i].trim();
        let hashes = t.chars().take_while(|c| *c == '#').count();
        if let Some(lang) = t.strip_prefix("```") {
            flush(&mut para, &mut out);
            let code: Vec<&str> = lines[i + 1..].iter().copied().take_while(|l| l.trim() != "```").collect();
            i += code.len() + 1;
            let mut block = json!({ "type": "codeBlock", "attrs": {}, "content": [] });
            if !lang.is_empty() {
                block["attrs"]["language"] = json!(lang);
            }
            if !code.join("\n").is_empty() {
                block["content"] = json!([{ "type": "text", "text": code.join("\n") }]);
            }
            out.push(block);
        } else if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
            flush(&mut para, &mut out);
            out.push(json!({ "type": "heading", "attrs": { "level": hashes }, "content": spans(t[hashes..].trim()) }));
        } else if item(t).is_some() {
            flush(&mut para, &mut out);
            // It goes on for as long as there are items, or lines that are set in.
            let more = |l: &str| !l.trim().starts_with("```") && (item(l.trim()).is_some() || (l.starts_with([' ', '\t']) && !l.trim().is_empty()));
            let mut end = i + 1;
            while end < lines.len() {
                let next = if lines[end].trim().is_empty() { end + 1 } else { end };
                if !lines.get(next).is_some_and(|l| more(l)) {
                    break;
                }
                end = next + 1;
            }
            let block: Vec<&str> = lines[i..end].iter().copied().filter(|l| !l.trim().is_empty()).collect();
            out.extend(lists(&block));
            i = end;
            continue;
        } else if t.is_empty() {
            flush(&mut para, &mut out);
        } else {
            para.push(t);
        }
        i += 1;
    }
    flush(&mut para, &mut out);
    json!({ "type": "doc", "version": 1, "content": out })
}

/// Lists, with what is set in further inside the item above it.
fn lists(lines: &[&str]) -> Vec<Value> {
    let depth = |l: &str| l.chars().take_while(|c| c.is_whitespace()).map(|c| if c == '\t' { 4 } else { 1 }).sum::<usize>();
    let top = lines.first().map_or(0, |l| depth(l));
    let mut out: Vec<Value> = vec![];
    let mut i = 0;
    while i < lines.len() {
        let (kind, first) = item(lines[i].trim()).unwrap_or(("bulletList", lines[i].trim()));
        let inside = lines[i + 1..].iter().take_while(|l| item(l.trim()).is_none() || depth(l) > top + 1).count();
        let inside = &lines[i + 1..i + 1 + inside];
        let own = inside.iter().take_while(|l| item(l.trim()).is_none()).count();
        let text = [&[first][..], &inside[..own].iter().map(|l| l.trim()).collect::<Vec<_>>()].concat().join(" ");
        let mut content = vec![json!({ "type": "paragraph", "content": spans(&text) })];
        content.extend(lists(&inside[own..]));
        let entry = json!({ "type": "listItem", "content": content });
        match out.last_mut().filter(|l| l["type"] == kind) {
            Some(list) => list["content"].as_array_mut().expect("made here").push(entry),
            None => {
                let mut list = json!({ "type": kind, "content": [entry] });
                // Steps go on counting after something that came between them, such as code.
                let from = lines[i].trim().split_once('.').and_then(|(n, _)| n.parse::<u32>().ok()).filter(|n| kind == "orderedList" && *n > 1);
                if let Some(n) = from {
                    list["attrs"] = json!({ "order": n });
                }
                out.push(list);
            }
        }
        i += 1 + inside.len();
    }
    out
}

/// The kind of list a line belongs to, and its text.
fn item(l: &str) -> Option<(&'static str, &str)> {
    if let Some(rest) = l.strip_prefix("- ").or(l.strip_prefix("* ")) {
        return Some(("bulletList", rest));
    }
    let (n, rest) = l.split_once(". ")?;
    (!n.is_empty() && n.len() < 4 && n.chars().all(|c| c.is_ascii_digit())).then_some(("orderedList", rest))
}

/// Jira refuses empty pieces of text.
fn spans(s: &str) -> Vec<Value> {
    let mut out = vec![];
    let mut plain = String::new();
    let mut rest = s;
    let push = |plain: &mut String, out: &mut Vec<Value>| {
        for (i, part) in std::mem::take(plain).split('\n').enumerate() {
            if i > 0 {
                out.push(json!({ "type": "hardBreak" }));
            }
            if !part.is_empty() {
                out.push(json!({ "type": "text", "text": part }));
            }
        }
    };
    while let Some(c) = rest.chars().next() {
        let marked = |open: &str, close: &str| {
            let inner = rest.strip_prefix(open)?;
            let end = inner.find(close).filter(|i| *i > 0)?;
            Some((&inner[..end], &inner[end + close.len()..]))
        };
        let found = if let Some((t, after)) = marked("`", "`") {
            Some((vec![json!({ "type": "text", "text": t, "marks": [{ "type": "code" }] })], after))
        } else if let Some((t, after)) = marked("**", "**") {
            // Jira does not allow bold code, so code inside stays code.
            let inner = spans(t).into_iter().map(|mut n| {
                if n["type"] == "text" && n["marks"][0]["type"] != "code" {
                    let mut marks = n["marks"].as_array().cloned().unwrap_or_default();
                    marks.push(json!({ "type": "strong" }));
                    n["marks"] = json!(marks);
                }
                n
            });
            Some((inner.collect(), after))
        } else if let Some((t, after)) = marked("[", "](") {
            after
                .split_once(')')
                .filter(|(url, _)| (url.starts_with("https://") || url.starts_with("http://")) && !t.contains('\n'))
                .map(|(url, after)| (vec![json!({ "type": "text", "text": t, "marks": [{ "type": "link", "attrs": { "href": url } }] })], after))
        } else {
            None
        };
        match found {
            Some((nodes, after)) => {
                push(&mut plain, &mut out);
                out.extend(nodes);
                rest = after;
            }
            None => {
                plain.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    push(&mut plain, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn addresses_are_only_jira_cloud() {
        for ok in ["acme", "acme.atlassian.net", " https://Acme.atlassian.net/jira/software/projects/ENG "] {
            assert_eq!(site(ok).unwrap(), "acme.atlassian.net");
        }
        for bad in ["", "jira.acme.com", "atlassian.net", "https://acme.atlassian.net.evil.com", "acme.atlassian.net@evil.com", "a.b.atlassian.net", "evil.com#.atlassian.net"] {
            assert!(site(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn text_survives_both_ways() {
        let md = "## Why\n\nThe **cache** is stale, see `a.rs`\nand [this](https://x.dev/1).\n\n- one\n- two é\n\n1. first\n2. second\n\n```rust\nlet a = 1;\n\nlet b = 2;\n```";
        assert_eq!(to_markdown(&from_markdown(md)), md);
        let doc = from_markdown("");
        assert_eq!(doc["content"], json!([]));
        let nested = "- a\n  - b\n    - c\n  - d\n- e";
        assert_eq!(to_markdown(&from_markdown(nested)), nested);
        assert_eq!(to_markdown(&from_markdown("1. a\n   - b\n\n2. c\n   goes on\n\ntext")), "1. a\n   - b\n2. c goes on\n\ntext");
        let steps = "1. a\n\n```\n  run\n```\n\n2. b\n3. c";
        assert_eq!(to_markdown(&from_markdown(steps)), steps);
        assert_eq!(from_markdown(steps)["content"][2]["attrs"]["order"], 2);
        assert_eq!(to_markdown(&from_markdown("**run `bun test` now** and **`x`**")), "**run **`bun test`** now** and `x`");
        let bold = from_markdown("**run `bun test`**")["content"][0]["content"].clone();
        assert_eq!(bold, json!([{ "type": "text", "text": "run ", "marks": [{ "type": "strong" }] }, { "type": "text", "text": "bun test", "marks": [{ "type": "code" }] }]));
        // Nothing here is a mark, and no piece of text is empty.
        for odd in ["a ** b", "`", "[x](javascript:alert(1))", "****", "2.5 is a number", "#hashtag"] {
            assert_eq!(to_markdown(&from_markdown(odd)), odd);
            assert!(!from_markdown(odd).to_string().contains("\"text\":\"\""), "{odd}");
        }
    }

    #[test]
    fn reads_what_jira_writes() {
        let t = |s: &str| json!({ "type": "text", "text": s });
        let p = |c: Value| json!({ "type": "paragraph", "content": [c] });
        let doc = json!({ "type": "doc", "content": [
            { "type": "panel", "content": [p(t("Careful"))] },
            { "type": "bulletList", "content": [{ "type": "listItem", "content": [p(t("a")), { "type": "bulletList", "content": [{ "type": "listItem", "content": [p(t("b"))] }] }] }] },
            { "type": "taskList", "content": [{ "type": "taskItem", "attrs": { "state": "DONE" }, "content": [t("done")] }] },
            { "type": "table", "content": [{ "type": "tableRow", "content": [{ "type": "tableCell", "content": [p(t("x"))] }, { "type": "tableCell", "content": [p(t("y"))] }] }] },
            p(json!({ "type": "mention", "attrs": { "id": "1", "text": "@Maya" } })),
            { "type": "mediaSingle", "content": [{ "type": "media", "attrs": {} }] },
        ] });
        assert_eq!(to_markdown(&doc), "Careful\n\n- a\n  - b\n\n- [x] done\n\n| x | y |\n@Maya\n\n(an attached file, not shown here)");
        assert_eq!(to_markdown(&Value::Null), "");
        assert_eq!(iso("2026-01-31T12:00:00.000+0200"), "2026-01-31T12:00:00+02:00");
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 2_000, failure_persistence: None, ..Default::default() })]

        /// Jira takes no empty text, and nothing that was written gets lost.
        #[test]
        fn text_for_jira_is_whole(md in "([a-c]{1,3}|[ \\n#*`\\[\\]().-]|\\*\\*|```|\n- |\n1\\. |\\]\\(https://x\\.y\\)){0,30}") {
            fn walk(n: &Value, said: &mut String) -> bool {
                if let Some(t) = n["text"].as_str() {
                    said.push_str(t);
                    return !t.is_empty();
                }
                said.push(' ');
                n["attrs"]["language"].as_str().inspect(|l| said.push_str(l));
                n["content"].as_array().is_none_or(|c| c.iter().all(|c| walk(c, said)))
            }
            let doc = from_markdown(&md);
            let mut said = String::new();
            prop_assert!(walk(&doc, &mut said), "an empty text: {doc}");
            let letters = |s: &str| s.replace("https://x.y", "").chars().filter(|c| c.is_ascii_lowercase()).collect::<String>();
            prop_assert_eq!(letters(&said), letters(&md), "{}", doc);
            to_markdown(&doc);
        }
    }
}
