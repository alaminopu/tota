use super::*;
use chrono::{Local, NaiveDate, TimeZone};
use std::collections::HashMap;
use tota_lib::day::{check_link, day};

/// What the calendar service answers, by path.
static CALENDARS: Mutex<Option<HashMap<String, (u16, String)>>> = Mutex::new(None);

pub fn calendar(path: &str) -> Option<(u16, &'static str, String)> {
    let name = path.strip_prefix("/calendar/")?;
    if let Some(to) = name.strip_prefix("to-") {
        let header = if to == "insecure" { "text/plain\r\nLocation: http://calendar.invalid/SECRET" } else { "text/plain\r\nLocation: /calendar/SECRET-moved" };
        return Some((302, header, String::new()));
    }
    let known = CALENDARS.lock().unwrap().as_ref().and_then(|all| all.get(name).cloned());
    let (code, body) = known.unwrap_or((404, "SECRET".into()));
    Some((code, "text/calendar", body))
}

/// Serve this under a secret link.
fn publish(name: &str, code: u16, body: &str) -> String {
    CALENDARS.lock().unwrap().get_or_insert_default().insert(name.into(), (code, body.into()));
    link(name)
}

fn link(name: &str) -> String {
    format!("http://127.0.0.1:{}/calendar/{name}", env().unwrap().port)
}

/// Noon, so that a test never straddles a change of the clock.
pub fn noon(date: &str) -> u64 {
    let at = date.parse::<NaiveDate>().unwrap().and_hms_opt(12, 0, 0).unwrap();
    Local.from_local_datetime(&at).earliest().unwrap().timestamp_millis() as u64
}

fn ics(title: &str) -> String {
    format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:1\r\nSUMMARY:{title}\r\nDTSTART:20260105T090000\r\nDTEND:20260105T093000\r\nRRULE:FREQ=DAILY\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")
}

/// The local date of a run, which can differ from today when a test runs at midnight.
fn date_of(at: u64) -> String {
    Local.timestamp_millis_opt(at as i64).unwrap().format("%Y-%m-%d").to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_day_shows_its_tasks_and_what_was_sent() {
    let Some(t) = setup("day") else { return };
    let id = t.start("ECHO hi", "ask").await;
    let r = t.done(&id).await;
    t.engine.audit("command", "Approved: ls", Some(&id));
    t.engine.audit("slack_reply", "On it", None);
    let date = date_of(r.created_at);
    let d = day(&t.engine, &date).await.unwrap();
    assert_eq!(d.date, date);
    assert_eq!(d.runs.len(), 1, "{d:#?}");
    assert!(d.runs[0].id == id && d.runs[0].messages.is_empty());
    assert!(!t.engine.get_run(&id).unwrap().messages.is_empty(), "the task keeps its messages");
    let sent: Vec<_> = d.moments.iter().map(|m| (m.action.as_str(), m.detail.as_str())).collect();
    assert_eq!(sent, [("slack_reply", "On it")]);
    assert!(d.spent_usd > 0.0);
    assert!(d.events.is_empty() && d.calendar_error.is_none(), "no calendar is connected");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_old_day_comes_from_a_long_history() {
    let Some(t) = setup("oldday") else { return };
    let home = t.engine.paths.home.clone();
    let run = |id: &str, created: &str, messages: &[&str]| {
        let messages: Vec<Value> = messages.iter().map(|d| json!({ "id": "m", "role": "user", "text": "x", "at": noon(d) })).collect();
        let run = json!({ "id": id, "title": id, "mode": "ask", "workspace": "", "status": "done", "createdAt": noon(created), "updatedAt": noon("2026-06-01"), "messages": messages });
        std::fs::create_dir_all(home.join("runs")).unwrap();
        std::fs::write(home.join("runs").join(format!("{id}.json")), run.to_string()).unwrap();
    };
    run("started", "2026-03-10", &["2026-03-10"]);
    run("continued", "2026-03-01", &["2026-03-01", "2026-03-10", "2026-03-20"]);
    run("published", "2026-03-02", &["2026-03-02"]);
    run("other", "2026-03-01", &["2026-03-01", "2026-03-20"]);

    // A year of history, with a damaged line, and two entries out of order.
    let mut log = String::new();
    for d in NaiveDate::from_ymd_opt(2025, 7, 1).unwrap().iter_days().take(365) {
        let date = d.to_string();
        for i in 0..20 {
            log += &json!({ "at": noon(&date) + i, "action": "discard", "detail": format!("{date} {i} {}", "é".repeat(60)) }).to_string();
            log += "\n";
        }
        if date == "2026-03-10" {
            log += "{ damaged\n";
            log += &json!({ "at": noon(&date) - 5, "action": "open_pr", "detail": "PR", "runId": "published" }).to_string();
            log += "\n";
        }
    }
    std::fs::write(t.engine.paths.audit(), &log).unwrap();
    std::fs::write(home.join("spend.json"), json!({ "2026-03-10": 1.5, "2026-03-11": 9.0 }).to_string()).unwrap();

    let e = Engine::new(home, Arc::new(|_, _| {}));
    let d = day(&e, "2026-03-10").await.unwrap();
    assert_eq!(d.runs.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["started", "published", "continued"]);
    assert_eq!(d.moments.len(), 21);
    assert_eq!((d.moments[0].action.as_str(), d.moments[0].run_id.as_deref()), ("open_pr", Some("published")));
    assert!(d.moments.is_sorted_by_key(|m| m.at) && d.moments[1..].iter().all(|m| m.detail.starts_with("2026-03-10")));
    assert_eq!(d.spent_usd, 1.5);
    for edge in ["2025-07-01", "2026-06-30"] {
        assert_eq!(day(&e, edge).await.unwrap().moments.len(), 20, "{edge}");
    }

    let empty = day(&e, "2024-02-29").await.unwrap();
    assert!(empty.runs.is_empty() && empty.moments.is_empty() && empty.events.is_empty());
    assert!(empty.spent_usd == 0.0 && empty.calendar_error.is_none());
    for bad in ["", "yesterday", "2026-02-30", "2026-3-10", "../secrets"] {
        assert!(day(&e, bad).await.unwrap_err().contains("not a date"), "{bad}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_calendar_survives_a_failing_service() {
    let Some(t) = setup("calendar") else { return };
    let url = publish("SECRET-ok", 200, &ics("Standup"));
    t.engine.update_secrets(|s| s.calendar_url = url.clone()).unwrap();
    let look = async || day(&t.engine, "2026-02-03").await.unwrap();

    let d = look().await;
    assert_eq!((d.events.len(), d.calendar_error), (1, None));
    let start = Local.timestamp_millis_opt(d.events[0].start as i64).unwrap();
    assert_eq!((d.events[0].title.as_str(), start.format("%Y-%m-%d %H:%M").to_string().as_str()), ("Standup", "2026-02-03 09:00"));

    // A recent copy is used again, and an older one when the service fails.
    publish("SECRET-ok", 500, "SECRET");
    assert_eq!(look().await.calendar_error, None);
    t.engine.calendar.expire().await;
    let d = look().await;
    let e = d.calendar_error.unwrap();
    assert_eq!(d.events.len(), 1);
    assert!(e.contains("out of date") && e.contains("500") && !e.contains("SECRET") && !e.contains("127.0.0.1"), "{e}");

    publish("SECRET-ok", 200, &ics("Retro"));
    t.engine.calendar.expire().await;
    let d = look().await;
    assert_eq!((d.events[0].title.as_str(), d.calendar_error), ("Retro", None));

    // Another link never shows the old calendar, and the rest of the day still works.
    t.engine.audit("slack_reply", "Sent", None);
    t.engine.update_secrets(|s| s.calendar_url = link("SECRET-gone")).unwrap();
    let sent = read_audit(&t.engine.paths, 1)[0].at;
    let d = day(&t.engine, &date_of(sent)).await.unwrap();
    let e = d.calendar_error.unwrap();
    assert!(d.events.is_empty() && d.moments.len() == 1);
    assert!(e.contains("Copy it again") && !e.contains("SECRET"), "{e}");

    t.engine.update_secrets(|s| s.calendar_url.clear()).unwrap();
    let d = look().await;
    assert!(d.events.is_empty() && d.calendar_error.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn only_working_calendar_links_are_accepted() {
    if env().is_none() {
        return;
    }
    check_link("").await.unwrap();
    check_link(&publish("SECRET-check", 200, &ics("Standup"))).await.unwrap();
    publish("SECRET-moved", 200, &ics("Standup"));
    check_link(&link("to-SECRET")).await.unwrap();

    // A port nothing listens on any more.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let big = format!("{}{}", ics("Standup"), "X".repeat(20 * 1024 * 1024));
    for (url, says) in [
        (publish("SECRET-page", 200, "<!doctype html><title>Sign in</title>"), "does not lead to a calendar"),
        (publish("SECRET-big", 200, &big), "larger than 20 MB"),
        (publish("SECRET-down", 503, ""), "error 503"),
        (link("SECRET-missing"), "does not work"),
        (link("to-insecure"), "not secure"),
        (format!("http://127.0.0.1:{closed}/SECRET"), "could not be reached"),
        ("http://calendar.invalid/SECRET".into(), "not secure"),
        ("SECRET".into(), "https://"),
    ] {
        let e = check_link(&url).await.unwrap_err();
        assert!(e.contains(says) && !e.contains("SECRET") && !e.contains("127.0.0.1"), "{url}: {e}");
    }
}
