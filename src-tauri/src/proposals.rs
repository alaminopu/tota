//! Things a task prepared to send: replies, issues, comments, reviews.

use crate::engine::Engine;
use crate::store::Proposal;
use std::sync::Arc;

pub async fn send(_e: &Arc<Engine>, _run: &str, _id: &str, _title: &str, _body: &str) -> Result<Proposal, String> {
    Err("This was already sent or dismissed.".into())
}

pub fn dismiss(_e: &Engine, _run: &str, _id: &str) -> Result<(), String> {
    Ok(())
}
