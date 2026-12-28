//! What waits for the user in Slack: messages that name them, direct messages, and threads they wrote in.
//! A conversation is one item, with all that was said since the user last answered. It goes once they do.

use crate::engine::Engine;
use crate::integrations::{Channel, Endpoint, SlackMessage, mentions, readable, slack, slack_as, slack_raw, slack_time, text, user_name};
use crate::util::now_ms;
use serde_json::Value;
use std::collections::HashMap;

/// Older messages are history, not work.
const DAYS: u64 = 14;
/// Slack allows some fifty requests a minute, and nobody writes in all of their old conversations at once.
const DMS_AT_ONCE: usize = 15;
const THREADS_AT_ONCE: usize = 12;
/// Today and the inbox ask at about the same time.
const FRESH_MS: u64 = 45_000;
const LIST_MS: u64 = 5 * 60_000;

#[derive(Default)]
pub(crate) struct Seen {
    /// Whose this is. With another account it starts over.
    of: (String, String),
    listed_at: u64,
    dms: Vec<Channel>,
    direct: HashMap<String, Direct>,
    /// By channel and first message.
    threads: HashMap<(String, String), Thread>,
    note: String,
}

#[derive(Default)]
struct Direct {
    checked_at: u64,
    /// The newest message, by anyone.
    latest: u64,
    item: Option<SlackMessage>,
    roots: Vec<Value>,
}

struct Thread {
    channel: Channel,
    latest: String,
    /// The user wrote in it, or follows it.
    mine: bool,
    item: Option<SlackMessage>,
}

/// Everything for the user, newest first, and what Tota could not look at.
pub async fn for_user(e: &Engine) -> Result<(Vec<SlackMessage>, String), String> {
    let cfg = e.config();
    let me = cfg.desk.slack_user.trim().to_string();
    // Until the user says who they are, nothing is theirs.
    if me.is_empty() {
        return Ok((vec![], String::new()));
    }
    let ep = slack(e).ok_or("Slack is not connected.")?;
    let since = now_ms().saturating_sub(DAYS * 24 * 3_600_000);
    let recent = |ts: &str| slack_time(ts) >= since;

    let mut seen = e.slack_seen.lock().await;
    let token = e.secrets().slack_token;
    let of = (me.clone(), token.clone());
    if seen.of != of {
        *seen = Seen { of, ..Default::default() };
    }

    let mut all = vec![];
    let mut roots: Vec<(Channel, Value)> = vec![];
    for (c, messages) in slack_raw(e, &cfg.channels(), "100").await? {
        for m in &messages {
            let raw = m["text"].as_str().unwrap_or("");
            if human(m) && m["user"] != me.as_str() && mentions(raw, &me) && recent(m["ts"].as_str().unwrap_or("")) {
                all.push(SlackMessage { why: "mention".into(), ..said(e, &ep, &c, &[m]).await });
            }
        }
        roots.extend(messages.into_iter().map(|m| (c.clone(), m)));
    }

    // A bot only has conversations of its own.
    let direct = cfg.desk.slack_direct && slack_as(&token) == "user";
    seen.note.clear();
    if direct {
        if let Err(why) = look_at_dms(e, &ep, &mut seen, &me, since).await {
            seen.note = why;
        }
        for c in &seen.dms {
            let Some(d) = seen.direct.get(&c.id) else { continue };
            all.extend(d.item.clone().filter(|m| recent(&m.latest)));
            roots.extend(d.roots.iter().map(|m| (c.clone(), m.clone())));
        }
    }
    if cfg.desk.slack_threads {
        look_at_threads(e, &ep, &mut seen, &me, since, roots).await;
        let here = |t: &Thread| direct || t.channel.why.is_empty();
        all.extend(seen.threads.values().filter(|t| t.mine && here(t)).filter_map(|t| t.item.clone()).filter(|m| recent(&m.latest)));
    }
    all.sort_by(|a, b| slack_time(&b.latest).cmp(&slack_time(&a.latest)).then_with(|| b.ts.cmp(&a.ts)));
    Ok((all, seen.note.clone()))
}

/// Bots are left out so that two agents can't keep each other busy. So is what Slack itself says about a channel.
fn human(m: &Value) -> bool {
    let plain = matches!(m["subtype"].as_str(), None | Some("file_share" | "thread_broadcast" | "me_message"));
    plain && !m["bot_id"].is_string() && m["user"].is_string() && (!m["text"].as_str().unwrap_or("").trim().is_empty() || m["files"].is_array())
}

/// What others said since the user last did. Oldest first, like `messages`.
fn unanswered<'a>(messages: &'a [Value], me: &str) -> Vec<&'a Value> {
    let from = messages.iter().rposition(|m| m["user"] == me).map_or(0, |i| i + 1);
    messages[from..].iter().filter(|m| human(m)).collect()
}

/// Several messages of one conversation as one.
async fn said(e: &Engine, ep: &Endpoint, c: &Channel, all: &[&Value]) -> SlackMessage {
    let (first, last) = (all[0], all[all.len() - 1]);
    let mut lines = vec![];
    for m in &all[all.len().saturating_sub(10)..] {
        let body = m["text"].as_str().unwrap_or("").trim();
        let who = user_name(e, ep, m["user"].as_str().unwrap_or("")).await;
        lines.push((who, if body.is_empty() { "(a file)".to_string() } else { readable(e, body) }));
    }
    let user = lines.last().map(|l| l.0.clone()).unwrap_or_default();
    let alone = lines.iter().all(|l| l.0 == user);
    let thread = first["thread_ts"].as_str().unwrap_or(first["ts"].as_str().unwrap_or(""));
    SlackMessage {
        channel_id: c.id.clone(),
        channel: c.name.clone(),
        ts: text(&first["ts"]),
        latest: text(&last["ts"]),
        // An answer to a direct message goes under it, not into a thread.
        thread: if c.why.is_empty() || first["thread_ts"].is_string() { thread.into() } else { String::new() },
        user,
        text: lines.into_iter().map(|(who, t)| if alone { t } else { format!("{who}: {t}") }).collect::<Vec<_>>().join("\n"),
        is_bot: false,
        why: c.why.clone(),
    }
}

async fn look_at_dms(e: &Engine, ep: &Endpoint, seen: &mut Seen, me: &str, since: u64) -> Result<(), String> {
    let now = now_ms();
    if now.saturating_sub(seen.listed_at) >= LIST_MS || crate::integrations::emulated().is_some() {
        seen.dms = conversations(ep, me).await?;
        seen.listed_at = now;
        let ids: Vec<&String> = seen.dms.iter().map(|c| &c.id).collect();
        seen.direct.retain(|id, _| ids.contains(&id));
    }
    // Those in use each time, and some of the others, so that all of them get their turn.
    let state = |c: &Channel| seen.direct.get(&c.id).map_or((0, 0), |d| (d.checked_at, d.latest));
    let fresh = if crate::integrations::emulated().is_some() { 0 } else { FRESH_MS };
    let mut due: Vec<&Channel> = seen.dms.iter().filter(|c| now.saturating_sub(state(c).0) >= fresh).collect();
    due.sort_by_key(|c| state(c).0);
    let (active, quiet): (Vec<&Channel>, Vec<&Channel>) = due.into_iter().partition(|c| state(c).1 >= since);
    let turn: Vec<Channel> = active.into_iter().take(DMS_AT_ONCE).chain(quiet.into_iter().take(DMS_AT_ONCE)).cloned().collect();
    for c in turn {
        let oldest = format!("{}", since / 1000);
        let v = match ep.slack_get("conversations.history", &[("channel", &c.id), ("limit", "50"), ("oldest", &oldest)]).await {
            Ok(v) => v,
            Err(why) if why.contains("permission") => return Err(why),
            // Too many at once, or offline: the rest has its turn next time.
            Err(_) => break,
        };
        let mut messages: Vec<Value> = v["messages"].as_array().cloned().unwrap_or_default();
        messages.reverse();
        let open = unanswered(&messages, me);
        let item = if open.is_empty() { None } else { Some(said(e, ep, &c, &open).await) };
        let latest = messages.last().map_or(0, |m| slack_time(m["ts"].as_str().unwrap_or("")));
        messages.retain(|m| m["reply_count"].as_u64() > Some(0));
        seen.direct.insert(c.id.clone(), Direct { checked_at: now_ms(), latest, item, roots: messages });
    }
    Ok(())
}

/// The user's direct messages, with one person or a few.
async fn conversations(ep: &Endpoint, me: &str) -> Result<Vec<Channel>, String> {
    let mut out = vec![];
    let mut cursor = String::new();
    for _ in 0..5 {
        let mut q = vec![("limit", "200"), ("exclude_archived", "true"), ("types", "im,mpim")];
        if !cursor.is_empty() {
            q.push(("cursor", &cursor));
        }
        let v = ep.slack_get("conversations.list", &q).await?;
        for c in v["channels"].as_array().into_iter().flatten() {
            let with = c["user"].as_str().unwrap_or("");
            let group = c["is_mpim"] == true;
            if !group && (with == me || with == "USLACKBOT" || c["is_user_deleted"] == true) {
                continue;
            }
            let name = if group { "Group message" } else { "Direct message" };
            out.push(Channel { id: text(&c["id"]), name: name.into(), is_member: true, why: "direct".into() });
        }
        cursor = text(&v["response_metadata"]["next_cursor"]);
        if cursor.is_empty() {
            break;
        }
    }
    Ok(out)
}

async fn look_at_threads(e: &Engine, ep: &Endpoint, seen: &mut Seen, me: &str, since: u64, roots: Vec<(Channel, Value)>) {
    seen.threads.retain(|_, t| slack_time(&t.latest) >= since);
    let mut due: Vec<(Channel, String, String)> = vec![];
    for (c, m) in &roots {
        let (ts, latest) = (text(&m["ts"]), text(&m["latest_reply"]));
        if m["reply_count"].as_u64().unwrap_or(0) == 0 || slack_time(&latest) < since || !maybe_mine(m, me) {
            continue;
        }
        if seen.threads.get(&(c.id.clone(), ts.clone())).is_none_or(|t| t.latest != latest) {
            due.push((c.clone(), ts, latest));
        }
    }
    due.sort_by_key(|d| std::cmp::Reverse(slack_time(&d.2)));
    // A busy channel moves on, but the conversations the user is in go on further up.
    let shown = |c: &str, ts: &str| roots.iter().any(|(x, m)| x.id == c && m["ts"] == ts);
    let further_up = seen.threads.iter().filter(|((c, ts), t)| t.mine && !shown(c, ts)).map(|((_, ts), t)| (t.channel.clone(), ts.clone(), t.latest.clone()));
    due.truncate(THREADS_AT_ONCE);
    due.extend(further_up.take(THREADS_AT_ONCE));
    for (c, ts, latest) in due {
        let oldest = format!("{}", since / 1000);
        let Ok(v) = ep.slack_get("conversations.replies", &[("channel", &c.id), ("ts", &ts), ("limit", "200"), ("oldest", &oldest)]).await else { break };
        let messages: Vec<Value> = v["messages"].as_array().cloned().unwrap_or_default();
        let root = messages.iter().find(|m| m["ts"] == ts.as_str());
        let mine = messages.iter().any(|m| m["user"] == me) || root.is_some_and(|r| r["subscribed"] == true || has(r, me));
        // The first message is no answer to anyone. Named in it, the user sees it as a mention.
        let replies: Vec<Value> = messages.iter().filter(|m| m["ts"] != ts.as_str()).cloned().collect();
        let open = unanswered(&replies, me);
        let latest = replies.last().map_or(latest, |m| text(&m["ts"]));
        let item = if !mine || open.is_empty() {
            None
        } else {
            let named = c.why.is_empty() && open.iter().any(|m| mentions(m["text"].as_str().unwrap_or(""), me));
            Some(SlackMessage { why: if named { "mention" } else { "thread" }.into(), thread: ts.clone(), ..said(e, ep, &c, &open).await })
        };
        seen.threads.insert((c.id.clone(), ts), Thread { channel: c, latest, mine, item });
    }
}

fn has(root: &Value, me: &str) -> bool {
    root["reply_users"].as_array().is_some_and(|all| all.iter().any(|u| u == me))
}

/// Slack names only the first few people of a thread.
fn maybe_mine(root: &Value, me: &str) -> bool {
    let named = root["reply_users"].as_array().map_or(0, Vec::len) as u64;
    root["user"] == me || root["subscribed"] == true || has(root, me) || root["reply_users_count"].as_u64().unwrap_or(u64::MAX) > named
}
