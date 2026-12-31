//! Routines start tasks from schedules and from Slack, Linear and GitHub.
//! They poll while the app is open.

use crate::engine::{Engine, StartRequest, untrusted_block};
use crate::integrations as api;
use crate::slack;
use crate::store::{Firing, Routine, Run, Source};
use crate::util::{is_today, now_ms};
use chrono::{DateTime, Datelike, Local, NaiveTime, TimeZone};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

struct Event {
    key: String,
    title: String,
    context: String,
    source: Option<Source>,
    /// When it was said, where that is known.
    at: u64,
    /// Someone may still be typing the rest of it.
    fresh: bool,
}

/// How long after a routine is saved its first look counts as right away.
const FIRST_MS: u64 = 5 * 60_000;
/// People write a direct message in several short ones. They should not be a task each.
const TYPING_MS: u64 = 45_000;

pub fn spawn(engine: Arc<Engine>) {
    tokio::spawn(async move {
        crate::line::resume(&engine);
        let mut n = 0u64;
        loop {
            tokio::time::sleep(Duration::from_secs(if n == 0 { 5 } else { 60 })).await;
            tick(&engine).await;
            if n % 2 == 0 {
                engine.refresh_prs().await;
                // On its own, so a slow service doesn't hold up routines.
                let e = engine.clone();
                tokio::spawn(async move {
                    crate::shared::look_all(&e).await;
                    crate::desk::tick(&e).await;
                });
            }
            if n % 60 == 1 {
                let e = engine.clone();
                tokio::spawn(async move { crate::warm::cool(&e).await });
            }
            n += 1;
        }
    });
}

pub async fn tick(engine: &Arc<Engine>) {
    if engine.paused() {
        return;
    }
    for r in engine.routines().into_iter().filter(|r| r.enabled) {
        let result = check(engine, &r).await;
        let _ = engine.update_routines(|all| {
            if let Some(x) = all.iter_mut().find(|x| x.id == r.id) {
                x.last_checked_at = Some(now_ms());
                x.last_error = result.err();
                if let Some(why) = &x.last_error {
                    failed(&mut x.history, why);
                }
            }
        });
    }
}

const KEPT: usize = 60;

fn note(history: &mut Vec<Firing>, one: Firing) {
    history.push(one);
    // The oldest go, also when an older one comes in late.
    history.sort_by_key(|f| f.at);
    let extra = history.len().saturating_sub(KEPT);
    history.drain(..extra);
}

/// It is tried again every minute, so the same trouble is one entry.
fn failed(history: &mut Vec<Firing>, why: &str) {
    match history.last_mut().filter(|f| f.error.as_deref() == Some(why)) {
        Some(same) => (same.at, same.times) = (now_ms(), same.times.saturating_add(1)),
        None => note(history, Firing { at: now_ms(), error: Some(why.into()), times: 1, ..Default::default() }),
    }
}

/// The user deletes tasks. The routine still knows how they ended.
pub fn forget_run(engine: &Engine, run: &Run) -> Result<(), String> {
    let Some(id) = &run.routine_id else { return Ok(()) };
    engine.update_routines(|all| {
        let Some(r) = all.iter_mut().find(|r| r.id == *id) else { return };
        if !r.history.iter().any(|f| f.run_id.as_deref() == Some(&run.id)) {
            // It is from before there was a history.
            note(&mut r.history, Firing { at: run.created_at, title: run.title.clone(), run_id: Some(run.id.clone()), times: 1, ..Default::default() });
        }
        for f in r.history.iter_mut().filter(|f| f.run_id.as_deref() == Some(&run.id)) {
            f.ended = Some(run.status);
        }
    })
}

async fn check(engine: &Arc<Engine>, r: &Routine) -> Result<(), String> {
    if r.trigger.kind == "schedule" {
        if schedule_due(r, Local::now()) {
            check_daily_limit(engine)?;
            mark(engine, &r.id, None, &HashSet::new(), true)?;
            if let Err(e) = fire(engine, r, None).await {
                unmark(engine, r, None)?;
                return Err(e);
            }
        }
        return Ok(());
    }
    let events = events(engine, r).await?;
    let here: HashSet<String> = events.iter().map(|e| e.key.clone()).collect();
    let Some(seen) = &r.seen else {
        // First look: remember what is already there and wait for new things. What was said since the routine was saved is new,
        // unless the first look came late, such as after Slack was connected. Then it is old by now.
        let soon = now_ms().saturating_sub(r.created_at) < FIRST_MS;
        let new = |e: &Event| soon && e.at >= r.created_at;
        return mark(engine, &r.id, Some(events.into_iter().filter(|e| !new(e)).map(|e| e.key).collect()), &here, false);
    };
    let seen: HashSet<&String> = seen.iter().collect();
    for ev in events.into_iter().rev().filter(|e| !e.fresh && !seen.contains(&e.key)) {
        check_daily_limit(engine)?;
        // Record it first: a crash may skip an event but never repeat one.
        mark(engine, &r.id, Some(vec![ev.key.clone()]), &here, true)?;
        let key = ev.key.clone();
        if let Err(e) = fire(engine, r, Some(ev)).await {
            // No task was created, so try this event again later.
            unmark(engine, r, Some(&key))?;
            return Err(e);
        }
    }
    Ok(())
}

fn check_daily_limit(engine: &Engine) -> Result<(), String> {
    let cap = engine.config().max_routine_runs_per_day;
    if started_today(engine) >= cap {
        return Err(format!("Reached the limit of {cap} routine tasks for today."));
    }
    Ok(())
}

fn unmark(engine: &Engine, before: &Routine, key: Option<&str>) -> Result<(), String> {
    engine.update_routines(|all| {
        if let Some(x) = all.iter_mut().find(|x| x.id == before.id) {
            x.last_fired_at = before.last_fired_at;
            if let Some(seen) = &mut x.seen {
                seen.retain(|k| Some(k.as_str()) != key);
            }
        }
    })
}

fn started_today(engine: &Engine) -> u32 {
    engine.list_runs().iter().filter(|r| r.routine_id.is_some() && is_today(r.created_at)).count() as u32
}

/// Notes what was handled. What is still there to see is never forgotten, or it would be new again.
fn remember(seen: &mut Vec<String>, keys: Vec<String>, here: &HashSet<String>) {
    seen.extend(keys);
    let mut extra = seen.len().saturating_sub(1000);
    seen.retain(|k| here.contains(k) || extra == 0 || { extra -= 1; false });
}

fn mark(engine: &Engine, id: &str, keys: Option<Vec<String>>, here: &HashSet<String>, fired: bool) -> Result<(), String> {
    engine.update_routines(|all| {
        if let Some(x) = all.iter_mut().find(|x| x.id == id) {
            if let Some(keys) = keys {
                remember(x.seen.get_or_insert_with(Vec::new), keys, here);
            }
            if fired {
                x.last_fired_at = Some(now_ms());
            }
        }
    })
}

fn schedule_due<Z: TimeZone>(r: &Routine, now: DateTime<Z>) -> bool {
    let since = r.last_fired_at.unwrap_or(r.created_at) as i64;
    let days = &r.trigger.days;
    if !days.is_empty() && !days.contains(&(now.weekday().number_from_monday() as u8)) {
        return false;
    }
    if r.trigger.every_minutes > 0 {
        let gap = i64::from(r.trigger.every_minutes.max(5)) * 60_000;
        return now.timestamp_millis() - since >= gap;
    }
    let Ok(at) = NaiveTime::parse_from_str(&r.trigger.daily_at, "%H:%M") else {
        return false;
    };
    // On the day the clocks go forward an hour is missing. What was to start in it starts right after.
    let day = now.date_naive().and_time(at);
    let Some(slot) = (0..=180).find_map(|m| (day + chrono::Duration::minutes(m)).and_local_timezone(now.timezone()).earliest()) else {
        return false;
    };
    now >= slot && since < slot.timestamp_millis()
}

fn has_word(r: &Routine, m: &api::SlackMessage) -> bool {
    let word = r.trigger.keyword.trim().to_lowercase();
    word.is_empty() || m.text.to_lowercase().contains(&word)
}

/// A message for the user.
fn from_slack(m: api::SlackMessage, site: Option<&str>, direct: bool) -> Event {
    // What others add below a mention is not another one.
    let key = format!("{}:{}", m.channel_id, if direct { &m.latest } else { &m.named });
    let at = api::slack_time(if direct { &m.latest } else { &m.named });
    let fresh = direct && now_ms().saturating_sub(api::slack_time(&m.latest)) < TYPING_MS;
    let (user, text) = (m.user.clone(), m.text.clone());
    let item = crate::desk::from_message(m, site).item;
    Event {
        key,
        title: format!("{}: {}", item.source.label, item.title),
        context: untrusted_block(&format!("{user} in Slack ({})", item.source.label), &text),
        source: Some(item.source),
        at,
        fresh,
    }
}

async fn events(engine: &Engine, r: &Routine) -> Result<Vec<Event>, String> {
    let t = &r.trigger;
    let keyword = t.keyword.trim().to_lowercase();
    match t.kind.as_str() {
        "slack" if t.messages.is_empty() => {
            let channels = api::parse_channels(&t.channel);
            if channels.is_empty() {
                return Err("Choose a Slack channel for this routine.".into());
            }
            // Someone who writes the word in a thread means it too. Without a word, every bit of talk would start a task.
            let replies = (!keyword.is_empty()).then(|| r.created_at.max(now_ms().saturating_sub(slack::REPLIES_MS)));
            let msgs = slack::said_in(engine, channels, replies, t.bots).await?;
            Ok(msgs
                .into_iter()
                .filter(|m| has_word(r, m))
                .map(|m| {
                    let place = format!("Slack #{}", m.channel);
                    let before = if m.before.is_empty() { String::new() } else { format!("\n\n{}", untrusted_block(&format!("the thread before that, in {place}"), &m.before)) };
                    Event {
                        key: format!("{}:{}", m.channel_id, m.ts),
                        title: format!("#{}: {}", m.channel, m.text.lines().next().unwrap_or("")),
                        context: untrusted_block(&format!("{} in {place}", m.user), &m.text) + &before,
                        at: api::slack_time(&m.ts),
                        source: Some(Source { kind: "slack".into(), id: m.ts, label: format!("#{}", m.channel), channel: m.channel_id, ts: m.thread, ..Default::default() }),
                        fresh: false,
                    }
                })
                .collect())
        }
        "slack" => {
            let direct = t.messages == "direct";
            if engine.config().desk.slack_user.trim().is_empty() {
                return Err("Tota doesn’t know which person in Slack you are. Choose yourself in Settings, Integrations.".into());
            }
            if direct && api::slack_as(&engine.secrets().slack_token) != "user" {
                return Err("Direct messages need your own Slack token, not a bot’s.".into());
            }
            let (all, note) = slack::everything(engine, direct).await?;
            if direct && !note.is_empty() && !all.iter().any(|m| m.is_direct()) {
                return Err(note);
            }
            let site = api::slack_site(engine).await;
            let ours = all.into_iter().filter(|m| if direct { m.is_direct() } else { m.why == "mention" }).filter(|m| has_word(r, m));
            Ok(ours.map(|m| from_slack(m, site.as_deref(), direct)).collect())
        }
        kind @ ("linear" | "jira" | "sentry") => {
            let label = t.label.trim().to_lowercase();
            let (name, (_, issues)) = match kind {
                "jira" => ("Jira", crate::jira::issues(engine).await?),
                "sentry" => ("Sentry", crate::sentry::issues(engine, true).await?),
                _ => ("Linear", api::linear_issues(engine).await?),
            };
            let cfg = engine.config();
            Ok(issues
                .into_iter()
                // Another project's issues are not this routine's.
                .filter(|i| cfg.project_for(kind, &i.identifier).is_none_or(|p| *p == r.workspace))
                .filter(|i| label.is_empty() || i.labels.iter().any(|l| l.to_lowercase() == label))
                .map(|i| Event {
                    key: i.id.clone(),
                    title: format!("{} {}", i.identifier, i.title),
                    context: untrusted_block(&format!("{name} issue {}", i.identifier), &format!("{}\n\n{}", i.title, i.description)),
                    source: Some(Source { kind: kind.into(), id: i.id, label: i.identifier, url: i.url, ..Default::default() }),
                    at: 0,
                    fresh: false,
                })
                .collect())
        }
        "github" => Ok(api::pull_requests(engine, &r.workspace)
            .await?
            .into_iter()
            .filter(|p| !p.is_draft && !p.branch.starts_with("tota/"))
            .map(|p| {
                let source = Source::pull(p.url.clone(), p.number);
                Event {
                    key: p.url,
                    title: format!("{} {}", source.label, p.title),
                    context: untrusted_block(&format!("{} by {}", source.pull_name(), p.author), &p.title),
                    source: Some(source),
                    at: 0,
                    fresh: false,
                }
            })
            .collect()),
        other => Err(format!("Unknown trigger: {other}")),
    }
}

async fn fire(engine: &Arc<Engine>, r: &Routine, ev: Option<Event>) -> Result<Run, String> {
    let untrusted = ev.is_some();
    let (title, prompt, source) = match ev {
        Some(mut ev) => {
            if let Some(s) = ev.source.as_ref().filter(|s| s.kind == "sentry") {
                ev.context += &match crate::sentry::latest(engine, &s.id).await {
                    Ok(seen) => format!("\n\n{}", untrusted_block("the newest event", &crate::util::truncate(&seen, 30_000))),
                    // The routine won't see this error again, so it goes on with what there is.
                    Err(why) => format!("\n\nThe stack trace could not be read: {}", crate::util::truncate(&why, 300)),
                };
            }
            (ev.title, format!("{}\n\n{}", r.instruction, ev.context), ev.source)
        }
        None => (r.title.clone(), r.instruction.clone(), None),
    };
    let run = engine
        .start(StartRequest {
            prompt,
            title,
            mode: r.mode.clone(),
            autopilot: r.autopilot && r.mode == "code",
            flow: r.workflow.clone(),
            no_ask: r.starts_work && r.mode == "ask",
            workspace: r.workspace.clone(),
            source,
            untrusted,
            routine_id: Some(r.id.clone()),
            ..Default::default()
        })
        .await?;
    started(engine, &r.id, &run);
    Ok(run)
}

fn started(engine: &Engine, id: &str, run: &Run) {
    // The task runs already, so a failure here is no reason to call it failed.
    let _ = engine.update_routines(|all| {
        if let Some(x) = all.iter_mut().find(|x| x.id == id) {
            note(&mut x.history, Firing { at: run.created_at, title: run.title.clone(), run_id: Some(run.id.clone()), times: 1, ..Default::default() });
        }
    });
}

/// "Run now", to see what the routine does: on the newest thing that matches, whether or not it is new. When there is
/// nothing, a try-out that only reads, so that there is always something to look at. What keeps the routine from
/// working at all, such as a service that is not connected, is the answer then.
pub async fn run_now(engine: &Arc<Engine>, id: &str) -> Result<Run, String> {
    let r = engine.routines().into_iter().find(|r| r.id == id).ok_or("That routine no longer exists.")?;
    if r.trigger.kind == "schedule" {
        return fire(engine, &r, None).await;
    }
    if let Some(ev) = events(engine, &r).await?.into_iter().next() {
        return fire(engine, &r, Some(ev)).await;
    }
    // Another kind of trigger can still have what was chosen for Slack before.
    if r.trigger.kind == "slack"
        && r.trigger.messages == "mentions"
        && let Some(m) = slack::last_mention(engine, |m| has_word(&r, m)).await?
    {
        let site = api::slack_site(engine).await;
        return fire(engine, &r, Some(from_slack(m, site.as_deref(), false))).await;
    }
    let what = match r.trigger.kind.as_str() {
        "slack" => "Slack message",
        "linear" => "Linear issue",
        "jira" => "Jira issue",
        "sentry" => "Sentry error",
        _ => "pull request",
    };
    let prompt = format!(
        "This is a try-out of a routine that starts whenever a new {what} matches. None does right now, so there is none to work on. Change nothing and send nothing.\n\nThese are the routine's instructions:\n<<<\n{}\n>>>\n\nCheck in this project whether they can be followed: whether the files, commands and tools they need are there, and whether anything in them is unclear. Then tell the user in a few lines what you will do when a {what} comes in, and what to fix first, if anything.",
        r.instruction
    );
    let run = engine.start(StartRequest { prompt, title: format!("Try-out: {}", r.title), mode: "ask".into(), workspace: r.workspace.clone(), routine_id: Some(r.id.clone()), ..Default::default() }).await?;
    started(engine, &r.id, &run);
    Ok(run)
}

/// Whether they are the same to the user, whatever happened since.
pub fn alike(a: &Routine, b: &Routine) -> bool {
    let own = |r: &Routine| serde_json::json!([r.title, r.enabled, r.workspace, r.trigger, r.instruction, r.mode, r.autopilot, r.workflow, r.starts_work]);
    own(a) == own(b)
}

/// Save a routine, new or changed. Gives its id.
pub fn put(all: &mut Vec<Routine>, mut r: Routine) -> String {
    if !crate::store::valid_id(&r.id) {
        r.id = (now_ms()..).map(|n| format!("r-{n}")).find(|id| !all.iter().any(|x| x.id == *id)).unwrap_or_default();
    }
    let id = r.id.clone();
    r.last_error = None;
    match all.iter_mut().find(|x| x.id == id) {
        Some(old) => {
            // A changed trigger, or a pause, starts fresh so a backlog never floods in.
            let same = serde_json::to_value(&old.trigger).ok() == serde_json::to_value(&r.trigger).ok() && old.workspace == r.workspace;
            let goes_on = same && (!r.enabled || old.enabled);
            r.seen = if goes_on { old.seen.clone() } else { None };
            r.created_at = if goes_on { old.created_at } else { now_ms() };
            r.last_fired_at = if goes_on { old.last_fired_at } else { None };
            r.history = std::mem::take(&mut old.history);
            *old = r;
        }
        None => {
            r.created_at = now_ms();
            r.seen = None;
            r.last_fired_at = None;
            all.insert(0, r);
        }
    }
    id
}

pub fn validate(r: &Routine) -> Result<(), String> {
    if r.title.trim().is_empty() || r.instruction.trim().is_empty() {
        return Err("Give the routine a name and instructions.".into());
    }
    if !matches!(r.mode.as_str(), "code" | "review" | "ask") {
        return Err("Choose what the routine does.".into());
    }
    let t = &r.trigger;
    match t.kind.as_str() {
        "slack" if !matches!(t.messages.as_str(), "" | "mentions" | "direct") => Err("Choose which Slack messages start it.".into()),
        "slack" if t.messages.is_empty() && api::parse_channels(&t.channel).is_empty() => Err("Choose a Slack channel.".into()),
        "schedule" if t.every_minutes == 0 && NaiveTime::parse_from_str(&t.daily_at, "%H:%M").is_err() => Err("Choose when the routine runs.".into()),
        "schedule" if t.days.iter().any(|d| !(1..=7).contains(d)) => Err("Choose days from Monday to Sunday.".into()),
        "slack" | "linear" | "jira" | "sentry" | "github" | "schedule" => Ok(()),
        _ => Err("Choose a trigger.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn the_history_drops_the_oldest() {
        let mut h: Vec<Firing> = (0..KEPT as u64).map(|n| Firing { at: 100 + n, ..Default::default() }).collect();
        note(&mut h, Firing { at: 1, ..Default::default() });
        assert!(h.len() == KEPT && h[0].at == 100, "an older one that comes in late pushes nothing newer out");
        note(&mut h, Firing { at: 500, ..Default::default() });
        assert!(h.len() == KEPT && h[0].at == 101 && h[KEPT - 1].at == 500);
        failed(&mut h, "No network");
        failed(&mut h, "No network");
        assert_eq!((h[KEPT - 1].times, h[KEPT - 2].at), (2, 500));
    }
    use crate::store::Trigger;

    #[test]
    fn daily_schedule_fires_once() {
        let at = |h, m| Local.with_ymd_and_hms(2026, 6, 10, h, m, 0).unwrap();
        let mut r = Routine {
            created_at: at(8, 0).timestamp_millis() as u64,
            trigger: Trigger { daily_at: "09:00".into(), ..Default::default() },
            ..Default::default()
        };
        let due = schedule_due;
        assert!(!due(&r, at(8, 59)));
        assert!(due(&r, at(9, 1)));
        r.last_fired_at = Some(at(9, 1).timestamp_millis() as u64);
        assert!(!due(&r, at(12, 0)));
        assert!(due(&r, at(9, 30) + chrono::Duration::days(1)));
    }

    #[test]
    fn runs_only_on_the_chosen_days() {
        // The 12th is a Friday.
        let at = |d, h| Local.with_ymd_and_hms(2026, 6, d, h, 0, 0).unwrap();
        let mut r = Routine {
            created_at: at(12, 10).timestamp_millis() as u64,
            trigger: Trigger { kind: "schedule".into(), daily_at: "09:00".into(), days: vec![1, 2, 3, 4, 5], ..Default::default() },
            ..Default::default()
        };
        assert!(!schedule_due(&r, at(13, 10)) && !schedule_due(&r, at(14, 10)));
        assert!(schedule_due(&r, at(15, 10)));
        r.trigger.every_minutes = 30;
        assert!(!schedule_due(&r, at(13, 10)) && schedule_due(&r, at(15, 0)));
        assert!(validate(&r).is_err(), "it has no instructions yet");
        (r.title, r.instruction, r.mode) = ("T".into(), "I".into(), "ask".into());
        assert!(validate(&r).is_ok());
        r.trigger.days = vec![8];
        assert!(validate(&r).is_err());
    }

    #[test]
    fn created_after_todays_slot_waits_until_tomorrow() {
        let at = |h| Local.with_ymd_and_hms(2026, 6, 10, h, 0, 0).unwrap();
        let r = Routine {
            created_at: at(15).timestamp_millis() as u64,
            trigger: Trigger { daily_at: "09:00".into(), ..Default::default() },
            ..Default::default()
        };
        assert!(!schedule_due(&r, at(16)));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 300, failure_persistence: None, ..Default::default() })]

        /// Whatever a routine has seen and can still see does not start it again.
        #[test]
        fn nothing_starts_a_routine_twice(rounds in proptest::collection::vec(0usize..700, 1..8), quiet in 1usize..50) {
            // A quiet channel, whose messages stay in sight, next to a busy one.
            let still: Vec<String> = (0..quiet).map(|n| format!("quiet:{n}")).collect();
            let (mut seen, mut n) = (vec![], 0);
            for new in rounds {
                let busy: Vec<String> = (n..n + new).map(|n| format!("busy:{n}")).collect();
                n += new;
                let here: HashSet<String> = still.iter().chain(&busy).cloned().collect();
                let had: HashSet<String> = seen.iter().cloned().collect();
                let fresh = still.iter().chain(&busy).filter(|k| !had.contains(*k)).cloned().collect();
                remember(&mut seen, fresh, &here);
                let had: HashSet<&String> = seen.iter().collect();
                prop_assert!(here.iter().all(|k| had.contains(k)), "forgot what is still there after {n}");
                prop_assert!(seen.len() < 3_000);
            }
        }

        /// A daily routine runs once on each of its days, also when the clocks change.
        #[test]
        fn a_daily_routine_runs_every_day(minute in 0u32..1440, start in 0i64..364, zone in prop_oneof![Just(chrono_tz::Europe::Amsterdam), Just(chrono_tz::America::New_York), Just(chrono_tz::Asia::Dhaka), Just(chrono_tz::Australia::Lord_Howe), Just(chrono_tz::America::Santiago)]) {
            let begin = zone.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap() + chrono::Duration::days(start);
            let trigger = Trigger { kind: "schedule".into(), daily_at: format!("{:02}:{:02}", minute / 60, minute % 60), ..Default::default() };
            let mut r = Routine { trigger, created_at: begin.timestamp_millis() as u64, ..Default::default() };
            let first = begin.date_naive() + chrono::Duration::days(1);
            let mut ran: Vec<chrono::NaiveDate> = vec![];
            for m in (0..5 * 24 * 60).step_by(7) {
                let now = begin + chrono::Duration::minutes(m);
                if schedule_due(&r, now) {
                    r.last_fired_at = Some(now.timestamp_millis() as u64);
                    ran.push(now.date_naive());
                }
            }
            for day in 0..3 {
                let day = first + chrono::Duration::days(day);
                prop_assert_eq!(ran.iter().filter(|d| **d == day).count(), usize::from(minute < 1430 || ran.contains(&day)), "{} at {} in {}: {:?}", day, r.trigger.daily_at, zone, ran);
            }
        }
    }
}
