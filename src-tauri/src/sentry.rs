//! Sentry: errors in production that wait for someone, and what is known about them.

use serde_json::{Value, json};

use crate::engine::Engine;
use crate::gitlab;
use crate::integrations::{Issue, client, emulated, net_error, text};
use crate::store::SentryLogin;
use crate::util::truncate;

const REJECTED: &str = "Sentry did not accept the token. Create a new personal token and connect again.";
/// An error nobody has seen for this long is not urgent.
const PERIOD: &str = "14d";

pub fn connected(e: &Engine) -> bool {
    !e.secrets().sentry.token.is_empty()
}

fn login(e: &Engine) -> Result<SentryLogin, String> {
    Some(e.secrets().sentry).filter(|l| !l.token.is_empty()).ok_or_else(|| "Sentry is not connected.".into())
}

/// Try a token before it is saved, and find the organization and where its data lives.
pub async fn check(raw: &str, org: &str, token: &str) -> Result<SentryLogin, String> {
    let mut l = SentryLogin { host: gitlab::host(raw, "sentry.io", "Sentry")?, org: org.trim().to_lowercase(), token: token.trim().into() };
    if l.token.is_empty() {
        return Err("Enter a personal token.".into());
    }
    // People paste the address they see, acme.sentry.io. Two of those are places, not organizations.
    if let Some(name) = l.host.strip_suffix(".sentry.io").filter(|n| !matches!(*n, "us" | "de" | "www")).map(String::from) {
        l.org = if l.org.is_empty() { name } else { l.org };
        l.host = "sentry.io".into();
    }
    let v = call(&l, client().get(format!("{}/api/0/organizations/", base(&l)))).await?;
    let all = v.as_array().ok_or("There is no Sentry at that address.")?;
    let names = || all.iter().take(8).map(|o| text(&o["slug"])).collect::<Vec<_>>().join(", ");
    let one = match (l.org.as_str(), &all[..]) {
        ("", [one]) => one,
        ("", []) => return Err("Your Sentry account is in no organization.".into()),
        ("", _) => return Err(format!("You are in several organizations. Enter the one to use: {}.", names())),
        (org, _) => all.iter().find(|o| o["slug"] == org).ok_or_else(|| format!("There is no organization {org} here. Yours: {}.", names()))?,
    };
    l.org = text(&one["slug"]);
    if !is_slug(&l.org) {
        return Err("Sentry's answer could not be read.".into());
    }
    // The token goes to that address from now on, so it has to be Sentry's own.
    let region = one["links"]["regionUrl"].as_str().and_then(|u| u.strip_prefix("https://")).map(|h| h.trim_end_matches('/'));
    if let Some(r) = region.filter(|r| l.host == "sentry.io" && r.strip_suffix(".sentry.io").is_some_and(is_slug)) {
        l.host = r.into();
    }
    search(&l, MINE, &[], 1).await.map(|_| l)
}

fn is_slug(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
}

fn base(l: &SentryLogin) -> String {
    emulated().map_or_else(|| format!("https://{}", l.host), |b| format!("{b}/sentry"))
}

async fn call(l: &SentryLogin, req: reqwest::RequestBuilder) -> Result<Value, String> {
    let res = req.bearer_auth(&l.token).send().await.map_err(|e| net_error("Sentry", e))?;
    let code = res.status().as_u16();
    let v: Value = res.json().await.unwrap_or(Value::Null);
    if (200..300).contains(&code) {
        return Ok(v);
    }
    let why = v["detail"].as_str().or(v["detail"]["message"].as_str()).unwrap_or("");
    Err(match code {
        401 => REJECTED.into(),
        403 => "Your Sentry token is not allowed to do that. It needs Read for Organization, and Read & Write for Issue & Event.".into(),
        429 => "Sentry is rate limiting requests. Tota will try again shortly.".into(),
        _ if !why.is_empty() => format!("Sentry: {why}"),
        404 => "Sentry could not find that.".into(),
        _ => format!("Sentry answered with an error ({code})."),
    })
}

const MINE: &str = "is:unresolved assigned:[me, my_teams]";

/// Assigned to the user or their team.
pub async fn mine(e: &Engine) -> Result<Vec<Issue>, String> {
    search(&login(e)?, MINE, &[], 100).await
}

/// Urgent errors in the user's own projects that nobody has taken.
pub async fn urgent(e: &Engine) -> Result<Vec<Issue>, String> {
    let Some(projects) = e.config().sentry_projects() else { return Ok(vec![]) };
    let mut all = search(&login(e)?, "is:unresolved is:unassigned", &projects, 100).await?;
    all.retain(|i| i.priority == 2);
    all.truncate(20);
    Ok(all)
}

/// Every open error, for the inbox and routines. Those of the user's projects come first,
/// so that a busy project elsewhere can't crowd them out.
/// `whole` asks for all or an error: a routine would take what was missing for new the next time.
pub async fn issues(e: &Engine, whole: bool) -> Result<(String, Vec<Issue>), String> {
    let l = login(e)?;
    let own = e.config().sentry_projects().unwrap_or_default();
    let any = search(&l, "is:unresolved", &[], 100);
    if own.is_empty() {
        let all = any.await?;
        return Ok((l.org, all));
    }
    let (own, any) = tokio::join!(search(&l, "is:unresolved", &own, 100), any);
    let mut all = own?;
    let known: std::collections::HashSet<String> = all.iter().map(|i| i.id.clone()).collect();
    let any = if whole { any? } else { any.unwrap_or_default() };
    all.extend(any.into_iter().filter(|i| !known.contains(&i.id)));
    Ok((l.org, all))
}

async fn search(l: &SentryLogin, query: &str, projects: &[String], limit: usize) -> Result<Vec<Issue>, String> {
    let limit = limit.to_string();
    let mut q = vec![("query", query), ("statsPeriod", PERIOD), ("sort", "date"), ("limit", &limit)];
    q.extend(projects.iter().map(|p| ("project", p.as_str())));
    let v = call(l, client().get(format!("{}/api/0/organizations/{}/issues/", base(l), l.org)).query(&q)).await?;
    Ok(v.as_array().ok_or("Sentry's answer could not be read.")?.iter().map(issue).collect())
}

fn issue(i: &Value) -> Issue {
    let number = |v: &Value| v.as_u64().or(v.as_str().and_then(|n| n.parse().ok())).unwrap_or(0);
    let count = |n: u64, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    let mut seen = vec![count(number(&i["count"]), "event")];
    if number(&i["userCount"]) > 0 {
        seen.push(count(number(&i["userCount"]), "user"));
    }
    Issue {
        id: text(&i["id"]),
        identifier: text(&i["shortId"]),
        title: text(&i["title"]),
        description: [text(&i["culprit"]), text(&i["metadata"]["value"])].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n"),
        url: Some(text(&i["permalink"])).filter(|u| u.starts_with("https://")).unwrap_or_default(),
        priority: match i["priority"].as_str() {
            Some("high") => 2,
            Some("medium") => 3,
            Some("low") => 4,
            _ => 0,
        },
        state: seen.join(", "),
        labels: ["regressed", "escalating", "new"].iter().filter(|s| i["substatus"] == **s).map(|s| s.to_string()).collect(),
        assignee: text(&i["assignedTo"]["name"]),
        creator: String::new(),
        // Every event moves the time it was last seen, so that says nothing about what is new.
        updated_at: text(&i["firstSeen"]),
    }
}

pub async fn comment(e: &Engine, id: &str, body: &str) -> Result<(), String> {
    let l = login(e)?;
    if !is_slug(id) {
        return Err("Tota no longer knows where this goes.".into());
    }
    call(&l, client().post(format!("{}/api/0/organizations/{}/issues/{id}/notes/", base(&l), l.org)).json(&json!({ "text": body }))).await.map(|_| ())
}

/// The newest event of an error, for the agent: where it was thrown, and in what circumstances.
pub async fn latest(e: &Engine, id: &str) -> Result<String, String> {
    let l = login(e)?;
    if !is_slug(id) {
        return Err("Tota no longer knows which error this is.".into());
    }
    let v = call(&l, client().get(format!("{}/api/0/organizations/{}/issues/{id}/events/latest/", base(&l), l.org))).await?;
    Ok(describe(&v))
}

/// Leaves out what may be about the person it happened to: who they are, what they sent, and the values of variables.
fn describe(v: &Value) -> String {
    let entry = |kind: &str| v["entries"].as_array().into_iter().flatten().find(|e| e["type"] == kind).map(|e| e["data"].clone()).unwrap_or_default();
    let mut out = vec![];
    let tag = |k: &str| v["tags"].as_array().into_iter().flatten().find(|t| t["key"] == k).map(|t| text(&t["value"])).filter(|s| !s.is_empty());
    let about: Vec<String> = ["environment", "release", "transaction", "level", "handled", "runtime", "browser", "os"].iter().filter_map(|k| Some(format!("{k}: {}", tag(k)?))).collect();
    out.push([format!("last seen: {}", text(&v["dateCreated"]))].into_iter().chain(about).collect::<Vec<_>>().join("\n"));
    let request = entry("request");
    if let Some(url) = request["url"].as_str() {
        out.push(format!("request: {} {}", text(&request["method"]), url.split(['?', '#']).next().unwrap_or("")));
    }
    // The last exception is the one that was not caught. Those before it caused it.
    for x in entry("exception")["values"].as_array().into_iter().flatten().rev() {
        out.push(format!("{}: {}\n{}", text(&x["type"]), truncate(&text(&x["value"]), 2000), frames(&x["stacktrace"])));
    }
    if entry("exception").is_null() {
        out.push(truncate(&text(&v["message"]), 2000));
    }
    let crumbs = entry("breadcrumbs");
    let crumbs: Vec<&Value> = crumbs["values"].as_array().into_iter().flatten().filter(|c| c["message"].as_str().is_some_and(|m| !m.trim().is_empty())).collect();
    if !crumbs.is_empty() {
        let last = crumbs.iter().rev().take(10).rev().map(|c| format!("- {}: {}", text(&c["category"]), truncate(text(&c["message"]).lines().next().unwrap_or(""), 200)));
        out.push(format!("What happened before it:\n{}", last.collect::<Vec<_>>().join("\n")));
    }
    out.retain(|s| !s.trim().is_empty());
    truncate(&out.join("\n\n"), 30_000)
}

/// Newest call first, as Sentry shows them. Other people's code is only named.
fn frames(trace: &Value) -> String {
    let mut code = 0;
    let lines = trace["frames"].as_array().into_iter().flatten().rev().take(40).map(|f| {
        let ours = f["inApp"] == true;
        let file = f["filename"].as_str().or(f["absPath"].as_str()).or(f["module"].as_str()).unwrap_or("?");
        let line = f["lineNo"].as_u64().map(|n| format!(":{n}")).unwrap_or_default();
        let mut s = format!("  {file}{line} in {}{}", f["function"].as_str().unwrap_or("?"), if ours { "" } else { " (library)" });
        if ours && code < 4 {
            code += 1;
            for c in f["context"].as_array().into_iter().flatten() {
                let mark = if c[0] == f["lineNo"] { ">" } else { " " };
                s += &format!("\n    {mark} {} | {}", c[0], truncate(&text(&c[1]), 200));
            }
        }
        s
    });
    lines.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_an_event_without_the_person() {
        let v = json!({
            "dateCreated": "2026-01-02T10:00:00Z", "user": { "email": "sam@example.com" }, "message": "",
            "tags": [{ "key": "release", "value": "1.2" }, { "key": "user", "value": "email:sam@example.com" }],
            "entries": [
                { "type": "request", "data": { "method": "POST", "url": "https://shop.dev/cart?token=abc", "cookies": [["s", "secret"]] } },
                { "type": "breadcrumbs", "data": { "values": [{ "category": "http", "message": "GET /cart" }, { "category": "ui", "message": null }] } },
                { "type": "exception", "data": { "values": [
                    { "type": "KeyError", "value": "id", "stacktrace": { "frames": [{ "filename": "db.py", "lineNo": 3, "function": "get", "inApp": true, "context": [], "vars": { "password": "x" } }] } },
                    { "type": "CartError", "value": "no cart", "stacktrace": { "frames": [
                        { "filename": "wsgi.py", "lineNo": 9, "function": "app", "inApp": false },
                        { "filename": "cart.py", "lineNo": 7, "function": "total", "inApp": true, "context": [[6, "def total():"], [7, "    return cart.sum"]] },
                    ] } },
                ] } },
            ],
        });
        assert_eq!(
            describe(&v),
            "last seen: 2026-01-02T10:00:00Z\nrelease: 1.2\n\nrequest: POST https://shop.dev/cart\n\nCartError: no cart\n  cart.py:7 in total\n      6 | def total():\n    > 7 |     return cart.sum\n  wsgi.py:9 in app (library)\n\nKeyError: id\n  db.py:3 in get\n\nWhat happened before it:\n- http: GET /cart"
        );
        assert_eq!(describe(&json!({ "message": "Queue is full" })), "last seen: \n\nQueue is full");
    }
}
