//! What waits for the user in Slack: messages that name them, direct messages, and threads they wrote in.
//! A conversation is one item, with all that was said since the user last answered. It goes once they do.

use crate::engine::Engine;
use crate::integrations::{Channel, Endpoint, SlackMessage, mentions, readable, slack, slack_as, slack_raw, slack_time, text, user_name};
use crate::util::now_ms;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

/// Older messages are history, not work.
const DAYS: u64 = 14;
/// Slack allows some fifty requests a minute, and nobody writes in all of their old conversations at once.
const DMS_AT_ONCE: usize = 15;
const THREADS_AT_ONCE: usize = 12;
/// Those the user is in take one small request each, and wait for them.
const KNOWN_AT_ONCE: usize = 30;
/// Today and the inbox ask at about the same time, and need not look twice. Tests set it.
pub static FRESH_MS: AtomicU64 = AtomicU64::new(10_000);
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
    /// Threads Slack could not give this time.
    failed: HashSet<(String, String)>,
    /// Whose turn it is of the threads that are not shown anymore.
    turn: usize,
    note: String,
}

#[derive(Default)]
struct Direct {
    checked_at: u64,
    /// The newest message, by anyone.
    latest: u64,
    /// What the user has not answered, as Slack gave it.
    open: Vec<Value>,
    roots: Vec<Value>,
}

struct Thread {
    channel: Channel,
    latest: String,
    /// The user wrote in it, or follows it.
    mine: bool,
    wrote: bool,
    /// What the user has not answered, as Slack gave it.
    open: Vec<Value>,
}

impl Seen {
    /// Whether the user answered this message in the thread below it. Slack says so with the message. When there is
    /// more in the thread that can't be read right now, the message stays, so that it is not lost.
    fn answered(&self, channel: &str, m: &Value, me: &str) -> bool {
        let key = (channel.to_string(), root_of(m).to_string());
        let t = self.threads.get(&key);
        if m["ts"] == key.1.as_str() && self.failed.contains(&key) {
            return t.is_some_and(|t| t.wrote && !t.open.is_empty());
        }
        has(m, me) || t.is_some_and(|t| t.wrote)
    }
}

/// Slack's times have six places. They are all as long, so they sort as text.
fn later(a: &str, b: &str) -> bool {
    a > b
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

    // What was answered from here is looked at again right away.
    for id in std::mem::take(&mut *e.slack_answered.lock().unwrap()) {
        if let Some(d) = seen.direct.get_mut(&id) {
            d.checked_at = 0;
        }
    }

    let mut all = vec![];
    let mut named: Vec<(Channel, Value)> = vec![];
    let mut chosen = HashSet::new();
    let mut roots: Vec<(Channel, Value)> = vec![];
    for (c, messages) in slack_raw(e, &cfg.channels(), "100").await? {
        chosen.insert(c.id.clone());
        for m in &messages {
            let raw = m["text"].as_str().unwrap_or("");
            if human(m) && m["user"] != me.as_str() && mentions(raw, &me) && recent(m["ts"].as_str().unwrap_or("")) {
                named.push((c.clone(), m.clone()));
            }
        }
        roots.extend(messages.into_iter().map(|m| (c.clone(), m)));
    }

    // A bot only has conversations of its own.
    let direct = cfg.desk.slack_direct && slack_as(&token) == "user";
    seen.note.clear();
    if direct {
        if let Err(why) = look_at_dms(&ep, &mut seen, &me, since).await {
            seen.note = why;
        }
        for c in &seen.dms {
            let Some(d) = seen.direct.get(&c.id) else { continue };
            roots.extend(d.roots.iter().map(|m| (c.clone(), m.clone())));
        }
    }
    seen.failed.clear();
    if !cfg.desk.slack_threads {
        seen.threads.clear();
    }
    if cfg.desk.slack_threads {
        // Not from a channel the user has since taken off the list.
        let here = |c: &Channel| if c.why.is_empty() { chosen.contains(&c.id) } else { direct };
        look_at_threads(&ep, &mut seen, &me, since, roots, here).await;
        for (key, t) in seen.threads.iter().filter(|(_, t)| t.mine && here(&t.channel)) {
            let mut open = t.open.clone();
            // The message that began it, or one sent to the channel too, belongs to the thread. What was read
            // of it is in there already, or answered.
            named.retain(|(c, m)| {
                if c.id != key.0 || root_of(m) != key.1 {
                    return true;
                }
                if later(m["ts"].as_str().unwrap_or(""), &t.latest) {
                    open.push(m.clone());
                    return false;
                }
                t.open.is_empty() && !seen.answered(&c.id, m, &me)
            });
            open.sort_by_key(ts);
            if open.last().is_some_and(|m| ts(m) >= since) {
                let mention = t.channel.why.is_empty() && open.iter().any(|m| mentions(m["text"].as_str().unwrap_or(""), &me));
                let why = if mention { "mention" } else { "thread" };
                all.push(SlackMessage { why: why.into(), thread: key.1.clone(), ..said(e, &ep, &t.channel, &open.iter().collect::<Vec<_>>()).await });
            }
        }
    }
    for c in seen.dms.iter().filter(|_| direct) {
        let Some(d) = seen.direct.get(&c.id) else { continue };
        // One can be answered in a thread below it. A reply that was sent here too is on the thread's line.
        let open: Vec<&Value> = d.open.iter().filter(|m| {
            let on_line = m["ts"] != root_of(m) && cfg.desk.slack_threads && seen.threads.get(&(c.id.clone(), root_of(m).to_string())).is_some_and(|t| t.mine);
            let answered = on_line || seen.answered(&c.id, m, &me);
            ts(m) >= since && !answered
        }).collect();
        if !open.is_empty() {
            all.push(said(e, &ep, c, &open).await);
        }
    }
    for (c, m) in named.iter().filter(|(c, m)| m["ts"] != root_of(m) || !seen.answered(&c.id, m, &me)) {
        all.push(SlackMessage { why: "mention".into(), ..said(e, &ep, c, &[m]).await });
    }
    all.sort_by(|a, b| slack_time(&b.latest).cmp(&slack_time(&a.latest)).then_with(|| b.ts.cmp(&a.ts)));
    Ok((all, seen.note.clone()))
}

fn ts(m: &Value) -> u64 {
    slack_time(m["ts"].as_str().unwrap_or(""))
}

/// The message that began the thread this one is in, or could begin.
fn root_of(m: &Value) -> &str {
    m["thread_ts"].as_str().or(m["ts"].as_str()).unwrap_or("")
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
    let me = e.config().desk.slack_user.trim().to_string();
    let mut lines: Vec<(String, String)> = vec![];
    let mut left_out = false;
    for (i, m) in all.iter().enumerate() {
        let body = m["text"].as_str().unwrap_or("").trim();
        // Of a long one the newest, what it began with, and what names the user.
        if i > 0 && i + 9 < all.len() && !mentions(body, &me) {
            left_out = true;
            continue;
        }
        if std::mem::take(&mut left_out)
            && let Some(before) = lines.last_mut()
        {
            before.1 += "\n…";
        }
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

async fn look_at_dms(ep: &Endpoint, seen: &mut Seen, me: &str, since: u64) -> Result<(), String> {
    let now = now_ms();
    if now.saturating_sub(seen.listed_at) >= LIST_MS || crate::integrations::emulated().is_some() {
        seen.dms = conversations(ep, me).await?;
        seen.listed_at = now;
        let ids: Vec<&String> = seen.dms.iter().map(|c| &c.id).collect();
        seen.direct.retain(|id, _| ids.contains(&id));
    }
    // Those in use each time, and some of the others, so that all of them get their turn.
    let state = |c: &Channel| seen.direct.get(&c.id).map_or((0, 0), |d| (d.checked_at, d.latest));
    let fresh = FRESH_MS.load(Ordering::Relaxed);
    let mut due: Vec<&Channel> = seen.dms.iter().filter(|c| now.saturating_sub(state(c).0) >= fresh).collect();
    due.sort_by_key(|c| state(c).0);
    let (active, quiet): (Vec<&Channel>, Vec<&Channel>) = due.into_iter().partition(|c| state(c).1 >= since);
    let turn: Vec<Channel> = active.into_iter().take(DMS_AT_ONCE).chain(quiet.into_iter().take(DMS_AT_ONCE)).cloned().collect();
    let mut note = Ok(());
    let mut refused = 0;
    for c in turn {
        let oldest = format!("{}", since / 1000);
        let v = match ep.slack_get("conversations.history", &[("channel", &c.id), ("limit", "50"), ("oldest", &oldest)]).await {
            Ok(v) => v,
            Err(why) => {
                // Too many at once, or offline: the rest has its turn next time.
                if !about_one(&why) {
                    break;
                }
                // One that can't be read must not keep the others from their turn.
                seen.direct.entry(c.id.clone()).or_default().checked_at = now_ms();
                if why.contains("permission") {
                    refused += 1;
                    note = Err(why);
                }
                if refused == 3 {
                    break;
                }
                continue;
            }
        };
        let mut messages: Vec<Value> = v["messages"].as_array().cloned().unwrap_or_default();
        messages.reverse();
        let open = unanswered(&messages, me).into_iter().cloned().collect();
        let latest = messages.last().map_or(0, |m| slack_time(m["ts"].as_str().unwrap_or("")));
        messages.retain(|m| m["reply_count"].as_u64() > Some(0));
        seen.direct.insert(c.id.clone(), Direct { checked_at: now_ms(), latest, open, roots: messages });
    }
    note
}

/// Whether Slack refused this one conversation, and not everything.
fn about_one(why: &str) -> bool {
    ["permission", "won't show that channel", "Slack: "].iter().any(|w| why.contains(w))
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

async fn look_at_threads(ep: &Endpoint, seen: &mut Seen, me: &str, since: u64, roots: Vec<(Channel, Value)>, here: impl Fn(&Channel) -> bool) {
    seen.threads.retain(|_, t| slack_time(&t.latest) >= since);
    for (c, m) in &roots {
        // All its replies were deleted.
        if m["reply_count"].as_u64().unwrap_or(0) == 0 {
            seen.threads.remove(&(c.id.clone(), text(&m["ts"])));
        }
    }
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
    // What goes on in a thread the user is in never waits behind ones that Tota does not know yet.
    let (mut known, mut unknown): (Vec<_>, Vec<_>) = due.into_iter().partition(|d| seen.threads.get(&(d.0.id.clone(), d.1.clone())).is_some_and(|t| t.mine));
    known.truncate(KNOWN_AT_ONCE);
    // Below a direct message, someone waits for nobody but the user.
    unknown.sort_by_key(|d| d.0.why.is_empty());
    unknown.truncate(THREADS_AT_ONCE);
    let mut due = known;
    due.extend(unknown);
    // A busy channel moves on, but the conversations the user is in go on further up.
    let shown = |c: &str, ts: &str| roots.iter().any(|(x, m)| x.id == c && m["ts"] == ts);
    let mut further_up: Vec<_> = seen.threads.iter().filter(|((c, ts), t)| t.mine && here(&t.channel) && !shown(c, ts)).map(|((_, ts), t)| (t.channel.clone(), ts.clone(), t.latest.clone())).collect();
    // There can be more than one look can read, so the next one goes on where this one ended.
    further_up.sort_by(|a, b| (&a.0.id, &a.1).cmp(&(&b.0.id, &b.1)));
    if further_up.len() > THREADS_AT_ONCE {
        let from = seen.turn % further_up.len();
        further_up.rotate_left(from);
        seen.turn = from + THREADS_AT_ONCE;
    }
    due.extend(further_up.into_iter().take(THREADS_AT_ONCE));
    for (c, ts, latest) in due {
        let key = (c.id.clone(), ts.clone());
        // One that could not be read before has nothing to go on from. One whose newest reply is gone is read anew.
        let known = seen.threads.get(&key).filter(|t| (t.mine || !t.open.is_empty()) && !later(&t.latest, &latest));
        let from = known.map_or(format!("{}", since / 1000), |t| t.latest.clone());
        let messages = match replies(ep, &c.id, &ts, &from).await {
            Ok(all) => all,
            // Gone, or not for the user anymore. Asked again when something is said in it.
            Err(why) if why.contains("not_found") || why.contains("permission") || why.contains("won't show that channel") => {
                seen.threads.insert((c.id.clone(), ts), Thread { channel: c, latest, mine: false, wrote: false, open: vec![] });
                continue;
            }
            // Slack has a bad moment with this one. What was read of it stays, and it is asked again next time.
            Err(why) if about_one(&why) => {
                seen.failed.insert(key);
                continue;
            }
            Err(_) => break,
        };
        let root = messages.iter().find(|m| m["ts"] == ts.as_str());
        // The first message is no answer to anyone.
        let new: Vec<Value> = messages.iter().filter(|m| m["ts"] != ts.as_str() && known.is_none_or(|t| later(m["ts"].as_str().unwrap_or(""), &t.latest))).cloned().collect();
        let answers = new.iter().any(|m| m["user"] == me);
        let wrote = answers || known.is_some_and(|t| t.wrote) || root.is_some_and(|r| r["user"] == me || has(r, me));
        let mine = wrote || root.is_some_and(|r| r["subscribed"] == true);
        let mut open: Vec<Value> = known.filter(|_| !answers).map(|t| t.open.clone()).unwrap_or_default();
        open.extend(unanswered(&new, me).into_iter().cloned());
        // Named at the start, and silent so far: that is what the replies are about.
        if let Some(r) = root.filter(|r| !wrote && !open.is_empty() && open[0]["ts"] != r["ts"] && human(r) && mentions(r["text"].as_str().unwrap_or(""), me)) {
            open.insert(0, r.clone());
        }
        // What was really read. If that is not all of it, the next time goes on from there.
        let latest = new.last().map(|m| text(&m["ts"])).or(known.map(|t| t.latest.clone())).unwrap_or(latest);
        seen.threads.insert(key, Thread { channel: c, latest, mine, wrote, open });
    }
}

/// What was said in a thread after a time, oldest first, below the message it is under. Of a very long one the first part.
async fn replies(ep: &Endpoint, channel: &str, thread: &str, after: &str) -> Result<Vec<Value>, String> {
    let mut all: Vec<Value> = vec![];
    let mut cursor = String::new();
    for _ in 0..5 {
        let mut q = vec![("channel", channel), ("ts", thread), ("limit", "200"), ("oldest", after)];
        if !cursor.is_empty() {
            q.push(("cursor", &cursor));
        }
        let v = match ep.slack_get("conversations.replies", &q).await {
            Ok(v) => v,
            Err(_) if !all.is_empty() => break,
            Err(why) => return Err(why),
        };
        for m in v["messages"].as_array().into_iter().flatten() {
            // Each part begins with the first message again.
            if !all.iter().any(|a| a["ts"] == m["ts"]) {
                all.push(m.clone());
            }
        }
        cursor = text(&v["response_metadata"]["next_cursor"]);
        if cursor.is_empty() {
            break;
        }
    }
    Ok(all)
}

fn has(root: &Value, me: &str) -> bool {
    root["reply_users"].as_array().is_some_and(|all| all.iter().any(|u| u == me))
}

/// Slack names only the first few people of a thread.
fn maybe_mine(root: &Value, me: &str) -> bool {
    let named = root["reply_users"].as_array().map_or(0, Vec::len) as u64;
    root["user"] == me || root["subscribed"] == true || has(root, me) || root["reply_users_count"].as_u64().unwrap_or(u64::MAX) > named
}
