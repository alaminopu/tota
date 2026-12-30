//! What waits for the user in Slack: messages that name them, direct messages, and threads they wrote in.
//! A conversation is one item, with all that was said since the user last answered. It goes once they do.

use crate::engine::Engine;
use crate::integrations::{Channel, Endpoint, SlackMessage, mentions, plain, slack, slack_as, slack_raw, slack_time, text, user_name};
use crate::store::Channels;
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
/// A routine looks this far back for replies, so that a night with the computer off loses none.
pub(crate) const REPLIES_MS: u64 = 24 * 3_600_000;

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

/// Everything the user wants listed, newest first, and what Tota could not look at.
pub async fn for_user(e: &Engine) -> Result<(Vec<SlackMessage>, String), String> {
    let d = e.config().desk;
    waiting(e, Kinds { direct: d.slack_direct, threads: d.slack_threads }).await
}

/// All that waits for the user, also what they don't want listed, for a routine.
pub(crate) async fn everything(e: &Engine, direct: bool) -> Result<(Vec<SlackMessage>, String), String> {
    waiting(e, Kinds { direct, threads: true }).await
}

/// Which messages to give, next to those that name the user in a channel.
#[derive(Clone, Copy)]
struct Kinds {
    direct: bool,
    threads: bool,
}

/// What is read is the same for everyone who asks, so that they don't make each other read it anew.
async fn waiting(e: &Engine, show: Kinds) -> Result<(Vec<SlackMessage>, String), String> {
    let cfg = e.config();
    let mut read = Kinds { direct: cfg.desk.slack_direct, threads: cfg.desk.slack_threads };
    let mut every = false;
    for r in e.routines().iter().filter(|r| r.enabled && r.trigger.kind == "slack" && !r.trigger.messages.is_empty()) {
        read.threads = true;
        read.direct |= r.trigger.messages == "direct";
        every |= r.trigger.messages == "mentions";
    }
    // One that is switched off can still be tried.
    read = Kinds { direct: read.direct || show.direct, threads: read.threads || show.threads };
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
    let personal = slack_as(&token) == "user";
    let direct = read.direct && personal;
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
    if !read.threads {
        seen.threads.clear();
    }
    if read.threads {
        // Not from a channel the user has since taken off the list.
        let here = |c: &Channel| if c.why.is_empty() { chosen.contains(&c.id) } else { direct };
        look_at_threads(&ep, &mut seen, &me, since, roots, every, here).await;
    }
    if show.threads {
        let here = |c: &Channel| if c.why.is_empty() { chosen.contains(&c.id) } else { show.direct && personal };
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
    for c in seen.dms.iter().filter(|_| show.direct && personal) {
        let Some(d) = seen.direct.get(&c.id) else { continue };
        // One can be answered in a thread below it. A reply that was sent here too is on the thread's line.
        let open: Vec<&Value> = d.open.iter().filter(|m| {
            let on_line = m["ts"] != root_of(m) && show.threads && seen.threads.get(&(c.id.clone(), root_of(m).to_string())).is_some_and(|t| t.mine);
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
    Ok((all, if show.direct { seen.note.clone() } else { String::new() }))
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
        lines.push((who, if body.is_empty() { "(a file)".to_string() } else { plain(e, ep, body).await }));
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
        named: all.iter().rev().find(|m| mentions(m["text"].as_str().unwrap_or(""), &me)).map(|m| text(&m["ts"])).unwrap_or_default(),
        before: String::new(),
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

/// With `every`, also threads that Slack does not connect with the user: someone may have named them there.
async fn look_at_threads(ep: &Endpoint, seen: &mut Seen, me: &str, since: u64, roots: Vec<(Channel, Value)>, every: bool, here: impl Fn(&Channel) -> bool) {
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
        if m["reply_count"].as_u64().unwrap_or(0) == 0 || slack_time(&latest) < since || !(every || maybe_mine(m, me)) {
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
    let likely = |d: &(Channel, String, String)| roots.iter().any(|(c, m)| c.id == d.0.id && m["ts"] == d.1.as_str() && maybe_mine(m, me));
    unknown.sort_by_cached_key(|d| (d.0.why.is_empty(), !likely(d)));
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
        let follows = wrote || root.is_some_and(|r| r["subscribed"] == true);
        let mut open: Vec<Value> = known.filter(|_| !answers).map(|t| t.open.clone()).unwrap_or_default();
        open.extend(unanswered(&new, me).into_iter().cloned());
        // Named at the start, and silent so far: that is what the replies are about.
        if let Some(r) = root.filter(|r| !wrote && !open.is_empty() && open[0]["ts"] != r["ts"] && human(r) && mentions(r["text"].as_str().unwrap_or(""), me)) {
            open.insert(0, r.clone());
        }
        // Slack does not always say that the user follows a thread, but one that names them is theirs.
        let mine = follows || open.iter().any(|m| mentions(m["text"].as_str().unwrap_or(""), me));
        // What was really read. If that is not all of it, the next time goes on from there.
        let latest = new.last().map(|m| text(&m["ts"])).or(known.map(|t| t.latest.clone())).unwrap_or(latest);
        seen.threads.insert(key, Thread { channel: c, latest, mine, wrote, open });
    }
}

impl SlackMessage {
    /// No channel can be called that: their names have no spaces.
    pub(crate) fn is_direct(&self) -> bool {
        self.channel.contains(' ')
    }
}

/// The newest message that names the user and fits, also when it is answered, to try a routine on. In the channels Tota
/// reads, and in the threads there that someone wrote in during the last day.
pub(crate) async fn last_mention(e: &Engine, fits: impl Fn(&SlackMessage) -> bool) -> Result<Option<SlackMessage>, String> {
    let ep = slack(e).ok_or("Slack is not connected.")?;
    let me = e.config().desk.slack_user.trim().to_string();
    let mut all: Vec<(Channel, Value, String)> = vec![];
    for (c, messages) in slack_raw(e, &e.config().channels(), "100").await? {
        for thread in below(e, &ep, &c, &messages, now_ms().saturating_sub(REPLIES_MS)).await {
            let root = thread.first().map_or(String::new(), |m| root_of(m).into());
            all.extend(thread.into_iter().skip(1).map(|m| (c.clone(), m, root.clone())));
        }
        all.extend(messages.into_iter().map(|m| (c.clone(), m.clone(), root_of(&m).into())));
    }
    all.retain(|(_, m, _)| human(m) && m["user"] != me.as_str() && mentions(m["text"].as_str().unwrap_or(""), &me));
    all.sort_by_key(|(_, m, _)| std::cmp::Reverse(ts(m)));
    for (c, m, thread) in all {
        let one = SlackMessage { why: "mention".into(), thread, ..said(e, &ep, &c, &[&m]).await };
        if fits(&one) {
            return Ok(Some(one));
        }
    }
    Ok(None)
}

/// Threads of the channels that routines watch, by channel and first message: the newest reply, and what was read.
pub(crate) type Below = HashMap<(String, String), (String, Vec<Value>)>;

/// What was said in channels, newest first, for a routine. `replies` adds those in threads since that time.
/// `apps` adds what others' apps say, but never Tota, so that it does not answer itself.
pub(crate) async fn said_in(e: &Engine, names: Vec<String>, replies_since: Option<u64>, apps: bool) -> Result<Vec<SlackMessage>, String> {
    let ep = slack(e).ok_or("Slack is not connected.")?;
    let tota = if apps { text(&ep.slack_get("auth.test", &[]).await?["user_id"]) } else { String::new() };
    let mut found: Vec<(Channel, Value, Vec<Value>)> = vec![];
    for (c, messages) in slack_raw(e, &Channels { only: names, also: vec![] }, "100").await? {
        if let Some(since) = replies_since {
            for thread in below(e, &ep, &c, &messages, since).await {
                for (i, m) in thread.iter().enumerate().skip(1).filter(|(_, m)| ts(m) >= since) {
                    found.push((c.clone(), m.clone(), thread[..i].to_vec()));
                }
            }
        }
        found.extend(messages.into_iter().map(|m| (c.clone(), m, vec![])));
    }
    let mut out: Vec<SlackMessage> = vec![];
    for (c, m, before) in found {
        let app = !m["bot_id"].is_null();
        let wanted = if app { apps && m["user"] != tota.as_str() } else { human(&m) };
        let raw = body(&m);
        // A reply that was sent to the channel too is there twice.
        if !wanted || raw.trim().is_empty() || out.iter().any(|x| x.channel_id == c.id && m["ts"] == x.ts.as_str()) {
            continue;
        }
        let mut lines = vec![];
        for b in before.iter().take(1).chain(before.iter().skip(1.max(before.len().saturating_sub(10)))) {
            lines.push(format!("{}: {}", author(e, &ep, b).await, plain(e, &ep, &body(b)).await));
        }
        out.push(SlackMessage {
            channel_id: c.id,
            channel: c.name,
            ts: text(&m["ts"]),
            latest: text(&m["ts"]),
            thread: before.first().map_or(root_of(&m), root_of).into(),
            user: author(e, &ep, &m).await,
            text: plain(e, &ep, &raw).await,
            is_bot: app,
            before: lines.join("\n"),
            ..Default::default()
        });
    }
    out.sort_by(|a, b| b.ts.cmp(&a.ts));
    Ok(out)
}

/// The threads below these messages with something said since. Read again only when there is something new.
async fn below(e: &Engine, ep: &Endpoint, c: &Channel, messages: &[Value], since: u64) -> Vec<Vec<Value>> {
    let mut known = e.slack_below.lock().await;
    known.retain(|_, (latest, _)| slack_time(latest) >= now_ms().saturating_sub(REPLIES_MS));
    let mut out = vec![];
    let mut asked = 0;
    let mut refused = false;
    for m in messages {
        let (root, latest) = (text(&m["ts"]), text(&m["latest_reply"]));
        if m["reply_count"].as_u64().unwrap_or(0) == 0 || slack_time(&latest) < since {
            continue;
        }
        let key = (c.id.clone(), root.clone());
        if known.get(&key).is_none_or(|(l, _)| *l != latest) && asked < THREADS_AT_ONCE && !refused {
            asked += 1;
            match replies(ep, &c.id, &root, &format!("{}", now_ms().saturating_sub(REPLIES_MS) / 1000)).await {
                Ok(all) => drop(known.insert(key.clone(), (latest, all))),
                // The others have their turn with the next look.
                Err(why) => refused = !about_one(&why),
            }
        }
        out.extend(known.get(&key).map(|(_, all)| all.clone()));
    }
    out
}

async fn author(e: &Engine, ep: &Endpoint, m: &Value) -> String {
    match m["user"].as_str() {
        Some(u) if m["bot_id"].is_null() => user_name(e, ep, u).await,
        _ => [&m["username"], &m["bot_profile"]["name"]].iter().find_map(|n| n.as_str().filter(|n| !n.is_empty())).unwrap_or("An app").into(),
    }
}

/// What a message says. Apps often put all of it in attachments and blocks.
fn body(m: &Value) -> String {
    let mut out = text(&m["text"]);
    if m["bot_id"].is_null() {
        return out;
    }
    let mut add = |v: &Value| {
        if let Some(s) = v.as_str().map(str::trim).filter(|s| !s.is_empty() && !out.contains(s)) {
            out = format!("{out}\n{s}").trim().to_string();
        }
    };
    let blocks = |all: &Value, add: &mut dyn FnMut(&Value)| {
        for b in all.as_array().into_iter().flatten() {
            add(&b["text"]["text"]);
            b["fields"].as_array().into_iter().flatten().for_each(|f| add(&f["text"]));
        }
    };
    blocks(&m["blocks"], &mut add);
    for a in m["attachments"].as_array().into_iter().flatten() {
        ["pretext", "title", "text"].iter().for_each(|k| add(&a[k]));
        for f in a["fields"].as_array().into_iter().flatten() {
            add(&f["title"]);
            add(&f["value"]);
        }
        blocks(&a["blocks"], &mut add);
        if a["title"].is_null() && a["text"].is_null() && a["blocks"].is_null() {
            add(&a["fallback"]);
        }
    }
    out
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
