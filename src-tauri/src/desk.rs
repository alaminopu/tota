//! The desk: the user's own work from every connected tool, across all their
//! projects, and the tasks Tota starts for it by itself.

use crate::engine::Engine;
use crate::store::{Run, Source};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DeskItem {
    /// Stable across refreshes.
    pub key: String,
    /// review: someone waits for the user's review. pr: the user's own open
    /// pull request. issue: assigned to the user. mention: Slack.
    pub kind: String,
    pub title: String,
    /// A short plain-text excerpt: the issue's description or the message.
    pub detail: String,
    pub who: String,
    pub url: String,
    pub source: Source,
    /// The project it belongs to. Empty when Tota can't tell.
    pub workspace: String,
    /// Last activity, in milliseconds.
    pub at: u64,
    /// Pull requests: pass | fail | pending | none.
    pub checks: String,
    /// Pull requests: APPROVED | CHANGES_REQUESTED | REVIEW_REQUIRED | "".
    pub review: String,
    pub is_draft: bool,
    /// Issues: Linear's 0 (none), 1 (urgent) to 4 (low).
    pub priority: i64,
    /// Issues: the state's name. Pull requests: the branch.
    pub state: String,
    pub additions: u64,
    pub deletions: u64,
    /// The newest task for this item.
    pub run_id: Option<String>,
    /// Why nothing was started by itself, if something should have been.
    pub held: Option<String>,
    pub dismissed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DeskError {
    /// github | linear | slack
    pub source: String,
    pub message: String,
}

/// Sent to the app as `tota:desk` whenever it changes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Desk {
    pub checked_at: u64,
    pub items: Vec<DeskItem>,
    pub errors: Vec<DeskError>,
    /// Tasks started by themselves today.
    pub started_today: u32,
}

pub fn current(_e: &Engine) -> Desk {
    Desk::default()
}

/// Look at every service again, then start what the settings allow.
pub async fn refresh(_e: &Arc<Engine>) {}

pub async fn tick(e: &Arc<Engine>) {
    if !e.paused() {
        refresh(e).await;
    }
}

pub async fn start(_e: &Arc<Engine>, _key: &str) -> Result<Run, String> {
    Err("That item is no longer on your desk.".into())
}

pub fn dismiss(_e: &Engine, _key: &str, _away: bool) -> Result<(), String> {
    Ok(())
}
