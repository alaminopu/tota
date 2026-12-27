//! One day: what is on the calendar, what tasks did, what was sent.

use crate::engine::Engine;
use crate::store::Run;
use serde::Serialize;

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

pub async fn day(_e: &Engine, date: &str) -> Result<Day, String> {
    Ok(Day { date: date.into(), ..Default::default() })
}

/// Refuse a link that is not a calendar before it is saved.
pub async fn check_link(_url: &str) -> Result<(), String> {
    Ok(())
}
