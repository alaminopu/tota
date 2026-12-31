//! The queue of a project: tasks that start one after the other, each when nothing else runs there.
//! A lined-up task has a worker that waits for its turn, like any task that waits for a free slot.
//! So it can be stopped, and hears what the user adds. The queue is kept over a restart.

use crate::engine::Engine;
use crate::research::blocked;
use crate::store::{Run, Status};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// After the last one, in every project, so that a place never has to change.
pub fn last(runs: &HashMap<String, Run>) -> u64 {
    runs.values().filter_map(|r| r.line).max().map_or(1, |n| n + 1)
}

/// Why it is not this task's turn. Empty when others are before it.
pub(crate) fn holds(runs: &HashMap<String, Run>, r: &Run) -> Option<String> {
    let why = blocked(runs, r);
    if why.is_some() {
        return why;
    }
    let here = || runs.values().filter(|x| x.workspace == r.workspace && x.id != r.id);
    // One that waits for another part of its work lets the others by.
    if here().any(|x| x.lined() && (x.line, &x.id) < (r.line, &r.id) && blocked(runs, x).is_none()) {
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

/// Take a slot, if this task may start now. In one step, so nothing can change in between.
pub fn claim(runs: &mut HashMap<String, Run>, id: &str, paused: bool, max: usize, now: u64) -> bool {
    if runs.values().filter(|r| r.status == Status::Running).count() >= max {
        return false;
    }
    // Whoever asked for it may have done so just before the pause.
    if paused || runs.get(id).is_some_and(|r| r.lined() && holds(runs, r).is_some()) {
        return false;
    }
    let Some(r) = runs.get_mut(id) else { return true };
    if r.line.take().is_some() {
        (r.line_why, r.line_at) = (String::new(), Some(now));
    }
    r.status = Status::Running;
    true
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

/// Who changes places to put a project's queue in this order.
pub fn places(runs: &HashMap<String, Run>, place: &str, ids: &[String]) -> Vec<(String, u64)> {
    let mut all: Vec<&Run> = runs.values().filter(|r| r.lined() && r.workspace == place).collect();
    all.sort_by_key(|r| r.line);
    let places: Vec<u64> = all.iter().filter_map(|r| r.line).collect();
    all.sort_by_key(|r| ids.iter().position(|id| *id == r.id).unwrap_or(usize::MAX));
    all.iter().zip(places).filter(|(r, to)| r.line != Some(*to)).map(|(r, to)| (r.id.clone(), to)).collect()
}

/// Put one project's queue in this order. What the caller did not know of stays behind the rest.
pub fn order(e: &Engine, ids: &[String]) -> Result<(), String> {
    let first = ids.first().ok_or("Say in which order.")?;
    let place = e.get_run(first)?.workspace;
    e.reline(|runs| places(runs, &place, ids));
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
