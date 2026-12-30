//! The queue of a project: tasks that start one after the other, each when nothing else runs there.
//! A lined-up task has a worker that waits for its turn, like any task that waits for a free slot.
//! So it can be stopped, and hears what the user adds. The queue is kept over a restart.

use crate::engine::Engine;
use crate::store::{Run, Status};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// After the last one, in every project, so that a place never has to change.
pub(crate) fn last(runs: &HashMap<String, Run>) -> u64 {
    runs.values().filter_map(|r| r.line).max().map_or(1, |n| n + 1)
}

/// Why it is not this task's turn. Empty when others are before it.
pub(crate) fn holds(runs: &HashMap<String, Run>, r: &Run) -> Option<String> {
    let here = || runs.values().filter(|x| x.workspace == r.workspace && x.id != r.id);
    if here().any(|x| x.lined() && (x.line, &x.id) < (r.line, &r.id)) {
        return Some(String::new());
    }
    // One that waits for the user may wait all night. It has its own copy, so the others go on.
    if let Some(busy) = here().filter(|x| x.status == Status::Running || (x.status == Status::Queued && x.line.is_none())).min_by_key(|x| (x.created_at, &x.id)) {
        return Some(format!("Starts after \u{201c}{}\u{201d}", busy.title));
    }
    // One can fail by itself. Two in a row have the same trouble, and so would the rest.
    let mut went: Vec<&Run> = here().filter(|x| x.line_at.is_some()).collect();
    went.sort_by_key(|x| std::cmp::Reverse(x.line_at));
    if went.len() > 1 && went[..2].iter().all(|x| x.status == Status::Error && !x.seen) {
        return Some("The last two failed. The queue goes on once you have looked at them".into());
    }
    None
}

/// The first tasks of each queue are waited for again after a start of the app.
pub fn resume(e: &Arc<Engine>) {
    for r in e.list_runs().iter().filter(|r| r.lined()) {
        e.wait_again(&r.id);
    }
}

/// Let it start as soon as there is room, whatever else runs in the project.
pub fn start_now(e: &Engine, id: &str) -> Result<(), String> {
    e.check_task(id)?;
    match e.update(id, |r| r.lined().then(|| (r.line, r.line_why) = (None, String::new()))).flatten() {
        Some(()) => Ok(()),
        None => Err("This task is no longer in the queue.".into()),
    }
}

/// Put one project's queue in this order. What the caller did not know of stays behind the rest.
pub fn order(e: &Engine, ids: &[String]) -> Result<(), String> {
    let first = ids.first().ok_or("Say in which order.")?;
    let place = e.get_run(first)?.workspace;
    let mut all: Vec<Run> = e.list_runs().into_iter().filter(|r| r.lined() && r.workspace == place).collect();
    all.sort_by_key(|r| r.line);
    let places: Vec<Option<u64>> = all.iter().map(|r| r.line).collect();
    all.sort_by_key(|r| ids.iter().position(|id| *id == r.id).unwrap_or(usize::MAX));
    for (r, to) in all.iter().zip(places).filter(|(r, to)| r.line != *to) {
        // Its turn may just have come.
        e.update(&r.id, |r| if r.lined() { r.line = to });
    }
    Ok(())
}

/// Take a task out of the queue for good.
pub async fn remove(e: &Arc<Engine>, id: &str) -> Result<(), String> {
    if !e.get_run(id)?.lined() {
        return Err("This task is no longer in the queue.".into());
    }
    e.stop(id);
    for _ in 0..60 {
        if !e.held(id) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // It started in the meantime, so there may be work worth keeping.
    if e.get_run(id)?.line_at.is_some() {
        return Err("It had just started, so it was stopped and kept.".into());
    }
    e.delete(id).await
}
