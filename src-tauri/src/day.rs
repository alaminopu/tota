//! One day: what is on the calendar, what tasks did, what was sent.

mod ics;
mod zones;

use crate::engine::Engine;
use crate::plan::only_plans;
use crate::store::{AuditEntry, Run, read_audit_between};
use crate::util::now_ms;
use chrono::{Local, NaiveDate, TimeZone};
use ics::Feed;
use reqwest::{StatusCode, Url};
use serde::Serialize;
use std::collections::HashSet;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

const FRESH_MS: u64 = 5 * 60_000;
/// Moving between days should not wait for a broken link each time.
const RETRY_MS: u64 = 30_000;
const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_BYTES: usize = 20 * 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalEvent {
    pub id: String,
    pub title: String,
    pub start: u64,
    pub end: u64,
    pub all_day: bool,
    pub location: String,
    /// A video meeting link, if there is one.
    pub join: String,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Moment {
    pub at: u64,
    /// The audit log's action, such as `open_pr`.
    pub action: String,
    pub detail: String,
    pub run_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    /// Local date, `2026-12-27`.
    pub date: String,
    pub events: Vec<CalEvent>,
    /// Why the calendar could not be read.
    pub calendar_error: Option<String>,
    /// Tasks that were started or worked on that day, newest first, without their messages.
    pub runs: Vec<Run>,
    pub moments: Vec<Moment>,
    pub spent_usd: f64,
}

pub async fn day(e: &Engine, date: &str) -> Result<Day, String> {
    let when = parse_date(date)?;
    let (from, to) = span(when).ok_or("Tota can't show that date.")?;

    let log = read_audit_between(&e.paths, from, to);
    let touched: HashSet<&str> = log.iter().filter_map(|a| a.run_id.as_deref()).collect();
    let runs = e.runs_where(|r| {
        let that_day = |at: u64| (from..to).contains(&at);
        that_day(r.created_at) || touched.contains(r.id.as_str()) || r.messages.iter().any(|m| that_day(m.at))
    });
    let (events, calendar_error) = events(e, when).await;
    Ok(Day {
        date: date.into(),
        events,
        calendar_error,
        runs,
        moments: moments(log),
        spent_usd: e.spend_by_day().get(date).copied().unwrap_or(0.0),
    })
}

/// When a day starts here, and when the next one does.
pub(crate) fn span(date: NaiveDate) -> Option<(u64, u64)> {
    let (from, to) = ics::bounds(date, &Local)?;
    Some((from.max(0) as u64, to.max(0) as u64))
}

/// The latest day before `before` on which something happened, which on a Monday is usually Friday.
pub(crate) fn last_worked(e: &Engine, before: NaiveDate) -> Option<NaiveDate> {
    let until = span(before)?.0;
    let mut planned = HashSet::new();
    let newest = e.pick_runs(|r| {
        if only_plans(r) {
            planned.insert(r.id.clone());
        }
        worked_at(r).filter(|at| *at < until).max()
    });
    let newest = newest.into_iter().max().unwrap_or(0);
    // The log can be long, and only what is newer still matters.
    let log = read_audit_between(&e.paths, newest, until);
    let done = |a: &&AuditEntry| !matches!(a.action.as_str(), "pause_all" | "resume_all") && !a.run_id.as_ref().is_some_and(|id| planned.contains(id));
    let last = log.iter().filter(done).map(|a| a.at).max().unwrap_or(0).max(newest);
    Local.timestamp_millis_opt(last as i64).single().filter(|_| last > 0).map(|t| t.date_naive())
}

/// When something was done in a task. Planning a day is not working on it: a routine does that on a free day too.
fn worked_at(r: &Run) -> impl Iterator<Item = u64> {
    let plans = only_plans(r);
    let mut asked = 0;
    let later = r.messages.iter().filter(move |m| {
        let said = m.role == "user" && m.from.is_none();
        asked += usize::from(said);
        !plans || (said && asked > 1)
    });
    (!plans).then_some(r.created_at).into_iter().chain(later.map(|m| m.at))
}

fn parse_date(date: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .ok()
        // The parser also takes `2026-1-5`, which is not how days are stored.
        .filter(|d| d.format("%Y-%m-%d").to_string() == date)
        .ok_or_else(|| "That is not a date Tota knows. Use year, month and day, such as 2026-01-31.".into())
}

/// What left Tota or was decided about a result. Answers to approvals are in the task itself.
fn moments(log: Vec<AuditEntry>) -> Vec<Moment> {
    let noise = ["plan", "command", "integration", "sensitive_path", "step_limit", "question", "prompt", "pause_all", "resume_all"];
    // Every pull request starts with a push; on its own it means the rest failed.
    let with_pr: HashSet<String> =
        log.iter().filter(|a| matches!(a.action.as_str(), "open_pr" | "update_pr")).filter_map(|a| a.run_id.clone()).collect();
    let mut all: Vec<Moment> = log
        .into_iter()
        .filter(|a| !noise.contains(&a.action.as_str()))
        .filter(|a| a.action != "push" || !a.run_id.as_ref().is_some_and(|id| with_pr.contains(id)))
        .map(|a| Moment { at: a.at, action: a.action, detail: a.detail, run_id: a.run_id })
        .collect();
    all.sort_by_key(|m| m.at);
    all
}

// ---- the calendar ---------------------------------------------------------------

/// The last download of the calendar.
#[derive(Default)]
pub struct Calendar(tokio::sync::Mutex<Copy>);

#[derive(Default)]
struct Copy {
    link: String,
    feed: Option<Arc<Feed>>,
    /// Wall clock, because other clocks stop while a laptop sleeps.
    checked_at: u64,
    error: Option<String>,
}

impl Calendar {
    /// Download again on the next look, however recent the copy is.
    pub async fn expire(&self) {
        self.0.lock().await.checked_at = 0;
    }

    async fn feed(&self, link: &str) -> (Option<Arc<Feed>>, Option<String>) {
        let mut copy = self.0.lock().await;
        if copy.link != link {
            *copy = Copy { link: link.into(), ..Default::default() };
        }
        let good_for = if copy.error.is_some() { RETRY_MS } else { FRESH_MS };
        if !link.is_empty() && now_ms().abs_diff(copy.checked_at) >= good_for {
            match download(link).await {
                Ok(feed) => (copy.feed, copy.error) = (Some(Arc::new(feed)), None),
                Err(e) if copy.feed.is_some() => copy.error = Some(format!("This may be out of date. {e}")),
                Err(e) => copy.error = Some(e),
            }
            copy.checked_at = now_ms();
        }
        (copy.feed.clone(), copy.error.clone())
    }
}

pub(crate) async fn events(e: &Engine, date: NaiveDate) -> (Vec<CalEvent>, Option<String>) {
    let (feed, error) = e.calendar.feed(e.secrets().calendar_url.trim()).await;
    let Some(feed) = feed else { return (vec![], error) };
    match tokio::task::spawn_blocking(move || feed.on(date, &Local)).await {
        Ok(events) => (events, error),
        Err(_) => (vec![], Some(UNREADABLE.into())),
    }
}

/// Refuse a link that is not a calendar before it is saved.
pub async fn check_link(url: &str) -> Result<(), String> {
    if url.trim().is_empty() {
        return Ok(());
    }
    download(url).await.map(|_| ())
}

const UNREADABLE: &str = "Tota could not read this calendar.";
const NOT_A_CALENDAR: &str = "That link does not lead to a calendar. Copy the secret or public iCal address from your calendar's settings; it often ends in .ics.";

/// Plain http is only for tests, which serve a calendar on this computer.
fn allowed(url: &Url) -> bool {
    let local = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    url.scheme() == "https" || (cfg!(debug_assertions) && local && url.scheme() == "http")
}

fn calendar_url(link: &str) -> Result<Url, String> {
    let link = link.trim();
    let https = match link.split_once("://") {
        Some((scheme, rest)) if ["webcal", "webcals"].iter().any(|s| scheme.eq_ignore_ascii_case(s)) => format!("https://{rest}"),
        _ => link.to_string(),
    };
    match Url::parse(&https) {
        Ok(url) if allowed(&url) => Ok(url),
        Ok(url) if url.scheme() == "http" => Err("That link is not secure. Use one that starts with https:// or webcal://.".into()),
        _ => Err("That is not a calendar link. It starts with https:// or webcal://.".into()),
    }
}

fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(TIMEOUT)
            .connect_timeout(Duration::from_secs(5))
            .user_agent("Tota")
            // The link is a secret, so the next address must not learn it.
            .referer(false)
            .redirect(reqwest::redirect::Policy::custom(|next| match allowed(next.url()) {
                true if next.previous().len() <= 5 => next.follow(),
                _ => next.error("not allowed"),
            }))
            .build()
            .expect("http client")
    })
}

/// Errors from the network name the link, so they are put in other words here.
fn plain(e: reqwest::Error) -> String {
    let why = if e.is_timeout() {
        "The calendar took too long to answer. Try again later."
    } else if e.is_redirect() {
        "The calendar link leads to an address that is not secure."
    } else {
        "The calendar could not be reached. Check your internet connection."
    };
    why.into()
}

async fn download(link: &str) -> Result<Feed, String> {
    let url = calendar_url(link)?;
    let owner = addresses(&url);
    let mut res = client().get(url).send().await.map_err(plain)?;
    match res.status() {
        s if s.is_success() => {}
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND | StatusCode::GONE => {
            return Err("The calendar link does not work, or no longer does. Copy it again from your calendar's settings.".into());
        }
        s => return Err(format!("The calendar service had a problem (error {}). Try again later.", s.as_u16())),
    }
    let mut body: Vec<u8> = vec![];
    while let Some(part) = res.chunk().await.map_err(plain)? {
        if body.len() + part.len() > MAX_BYTES {
            return Err("This calendar is larger than 20 MB, which is more than Tota can read.".into());
        }
        body.extend_from_slice(&part);
    }
    let feed = tokio::task::spawn_blocking(move || ics::parse(&body, &owner)).await;
    feed.map_err(|_| UNREADABLE)?.ok_or_else(|| NOT_A_CALENDAR.into())
}

/// Google puts the owner's address in the link, which tells what they declined.
fn addresses(url: &Url) -> Vec<String> {
    url.path().replace("%40", "@").split('/').filter(|p| p.contains('@')).map(String::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_dates() {
        assert!(parse_date("2026-12-27").is_ok() && parse_date("2028-02-29").is_ok());
        for bad in ["", "today", "2026-1-5", "2026-02-30", "27-12-2026", " 2026-12-27", "+2026-12-27", "2026-12-27T00:00", "../../etc"] {
            assert!(parse_date(bad).unwrap_err().contains("2026-01-31"), "{bad}");
        }
    }

    #[test]
    fn links_must_be_secure_and_stay_out_of_errors() {
        let host = |l: &str| calendar_url(l).map(|u| (u.scheme().to_string(), u.host_str().unwrap().to_string()));
        assert_eq!(host("webcal://p01.example.com/x").unwrap(), ("https".into(), "p01.example.com".into()));
        assert_eq!(host(" WebCal://example.com/x ").unwrap().0, "https");
        assert!(host("https://example.com/x").is_ok());
        for bad in ["http://example.com/SECRET", "file:///SECRET", "SECRET", "ftp://example.com/SECRET", "http://127.0.0.1.example.com/SECRET"] {
            let e = calendar_url(bad).unwrap_err();
            assert!(e.contains("https://") && !e.contains("SECRET"), "{e}");
        }
    }

    #[test]
    fn owner_comes_from_the_link() {
        let url = Url::parse("https://calendar.example.com/calendar/ical/maya%40example.com/private-x/basic.ics").unwrap();
        assert_eq!(addresses(&url), ["maya@example.com"]);
    }

    #[test]
    fn moments_leave_out_what_nobody_misses() {
        let entry = |at, action: &str, run: &str| AuditEntry { at, action: action.into(), detail: String::new(), run_id: Some(run.into()), feedback: String::new() };
        let log = vec![entry(3, "open_pr", "a"), entry(1, "command", "a"), entry(2, "push", "a"), entry(4, "push", "b"), entry(5, "pause_all", "a")];
        let all: Vec<_> = moments(log).into_iter().map(|m| (m.at, m.action)).collect();
        assert_eq!(all, [(3, "open_pr".to_string()), (4, "push".to_string())]);
    }
}
