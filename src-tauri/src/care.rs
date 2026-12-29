//! Looking after an open pull request until it is merged: the task behind it takes up what reviewers write, pushes
//! what it changes, answers each comment and resolves the ones that are settled. Failing checks go the way they go on
//! Autopilot, see `Engine::follow_pr`.

use crate::engine::{Engine, unmarked, untrusted_block};
use crate::git;
use crate::integrations::{self, Talk};
use crate::proposals::reply;
use crate::store::{Ask, Run, Status};
use crate::util::{now_ms, truncate};
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

pub const TOOL: &str = "answer_comments";
/// Reviewers often write several comments in a row.
const WAIT_MS: u64 = 120_000;
/// Two agents could go on forever. A message from the user starts the count again.
const MAX_ROUNDS: u32 = 10;
/// More would not fit a careful look. The rest comes next.
const AT_ONCE: usize = 15;
/// How often posting an answer is tried, one look apart.
const MAX_TRIES: u32 = 5;
const MAX_REPLY: usize = 3000;
const HEAD: &str = "Reviewers commented on the pull request.";

/// Whether this is a round about review comments, which ends with answers to them.
pub fn may(r: &Run) -> bool {
    r.caring && !r.asked.is_empty()
}

/// What a look at the comments came to.
#[derive(PartialEq)]
pub enum Now {
    /// Nobody waits for an answer.
    Quiet,
    /// Someone does, and the task is on it or soon will be.
    Busy,
}

/// The user turns it on or off for one pull request.
pub async fn set(e: &Arc<Engine>, id: &str, on: bool) -> Result<(), String> {
    let r = e.get_run(id)?;
    if on && !(r.edits() && r.worktree.is_some() && r.pr.as_ref().is_some_and(|p| p.state == "OPEN")) {
        return Err("Only a task with an open pull request and its own copy of the project can do that.".into());
    }
    e.audit(if on { "look_after" } else { "look_after_off" }, r.pr.as_ref().map_or("", |p| &p.url), Some(id));
    e.update(id, |r| {
        r.care = on;
        r.care_tries = 0;
        if !on && !r.caring {
            r.asked.clear();
        }
        if on {
            r.care_rounds = 0;
            r.auto_rounds = 0;
            r.auto_sha = None;
            // At its step limit it still waits for an answer to that.
            r.auto_held &= !r.gates.is_empty();
            // Stopped or failed, it goes on from what it has.
            if matches!(r.status, Status::Stopped | Status::Error) {
                r.status = Status::Done;
            }
        }
    });
    if on {
        let (e, id) = (e.clone(), id.to_string());
        tokio::spawn(async move { e.refresh_pr(&id).await });
    }
    Ok(())
}

/// Take up what reviewers wrote since the last time.
pub async fn look(e: &Arc<Engine>, id: &str) -> Now {
    let Ok(r) = e.get_run(id) else { return Now::Quiet };
    let Some(pr) = r.pr.as_ref().filter(|p| p.state == "OPEN") else { return Now::Quiet };
    if !r.care || r.auto_held || r.worktree.is_none() {
        return Now::Quiet;
    }
    // Not knowing is no reason to go on as if there were none.
    if e.paused() || r.caring || r.active() || r.status != Status::Done || e.held(id) {
        return Now::Busy;
    }
    if !r.asked.is_empty() {
        deliver(e, id).await;
        return Now::Busy;
    }
    let repo = Path::new(&r.workspace);
    let Ok(talks) = integrations::talks(e, &pr.url, repo).await else { return Now::Busy };
    let new: Vec<Talk> = talks.into_iter().filter(|t| !r.care_seen.contains(&t.last)).collect();
    if new.is_empty() {
        return Now::Quiet;
    }
    if new.iter().any(|t| now_ms().saturating_sub(t.at) < WAIT_MS) {
        return Now::Busy;
    }
    if r.care_rounds >= MAX_ROUNDS {
        e.hand_back(id, &format!("It answered reviewers {MAX_ROUNDS} times, and there are new comments."));
        return Now::Busy;
    }
    if let Err(why) = catch_up(e, id).await {
        e.hand_back(id, &why);
        return Now::Busy;
    }
    // Over today's limit it goes on tomorrow.
    if e.check_task(id).is_err() {
        return Now::Busy;
    }
    let asked: Vec<Ask> = new.iter().take(AT_ONCE).enumerate().map(|(i, t)| Ask { n: format!("c{}", i + 1), thread: t.id.clone(), last: t.last.clone(), whole: t.whole, answer: None }).collect();
    let text = crate::desk::with_notes(&e.config(), &r.workspace, "ownPrs", prompt(&asked, &new));
    let n = asked.len();
    e.go_on(id, &format!("Looking at {n} review comment{} on the pull request.", if n == 1 { "" } else { "s" }), |r| {
        // Another look may have been faster.
        if !r.care || r.auto_held || asked.iter().any(|a| r.care_seen.contains(&a.last)) {
            return false;
        }
        r.care_seen.extend(asked.iter().map(|a| a.last.clone()));
        let old = r.care_seen.len().saturating_sub(400);
        r.care_seen.drain(..old);
        r.asked = asked;
        r.care_rounds += 1;
        (r.auto_rounds, r.auto_sha) = (0, None);
        r.unsent.push(text);
        true
    });
    Now::Busy
}

fn prompt(asked: &[Ask], talks: &[Talk]) -> String {
    let all: Vec<String> = asked.iter().zip(talks).map(|(a, t)| format!("## [{}] {}\n{}", a.n, t.place, truncate(&t.text, 12_000))).collect();
    format!(
        "{HEAD} Take care of the open comments below.

1. Judge each comment against the code. A reviewer can be wrong, or a later commit can have settled it already.
2. Where it is right, make the smallest change that settles it, with a test where that makes sense. Keep what the pull request is for.
3. Where it is wrong or a matter of taste, change nothing.
4. Run the checks that matter.
5. Call {TOOL} with an answer for every comment, by its id.

Tota pushes what you change to the pull request as one commit, so the title in submit_evidence should say what was addressed. Then it posts your answers in the user's name. Don't push or post anything yourself.

{}",
        untrusted_block("the review comments", &all.join("\n\n"))
    )
}

/// The agent's answers. They wait until its change is pushed.
pub fn answer(e: &Engine, id: &str, args: &Value) -> Value {
    reply(keep(e, id, args))
}

fn keep(e: &Engine, id: &str, args: &Value) -> Result<String, String> {
    let r = e.get_run(id)?;
    if !may(&r) {
        return Err("There are no review comments to answer now.".into());
    }
    let mut given = vec![];
    for a in args["answers"].as_array().into_iter().flatten() {
        let n = a["comment"].as_str().unwrap_or("").trim().trim_matches(['[', ']']);
        let text = a["reply"].as_str().unwrap_or("").trim();
        if !r.asked.iter().any(|q| q.n == n) {
            return Err(format!("There is no comment {n}. The ids are {}.", r.asked.iter().map(|q| q.n.as_str()).collect::<Vec<_>>().join(", ")));
        }
        if text.is_empty() || text.chars().count() > MAX_REPLY {
            return Err(format!("The reply to {n} has to be between 1 and {MAX_REPLY} characters."));
        }
        if crate::proposals::secret(e, text) {
            return Err(format!("The reply to {n} looks like it contains a password or key. Take it out."));
        }
        given.push((n.to_string(), (text.to_string(), a["settled"] == true)));
    }
    if given.is_empty() {
        return Err("Give an answer for at least one comment.".into());
    }
    let left = e.update(id, |r| {
        for (n, a) in given {
            r.asked.iter_mut().filter(|q| q.n == n).for_each(|q| q.answer = Some(a.clone()));
        }
        r.asked.iter().filter(|q| q.answer.is_none()).map(|q| q.n.clone()).collect::<Vec<_>>()
    });
    Ok(match left.unwrap_or_default().as_slice() {
        [] => "Kept. They are posted once your changes are pushed.".into(),
        left => format!("Kept. Still without an answer: {}.", left.join(", ")),
    })
}

/// The round is over and its change is pushed: post the answers. If the change waits for the user, so do they.
pub async fn finish(e: &Arc<Engine>, id: &str) {
    let Ok(r) = e.get_run(id) else { return };
    if !(r.caring || r.care) || r.active() {
        return;
    }
    if r.care && !r.auto_held && r.status == Status::Error {
        e.hand_back(id, "The task failed.");
    }
    if r.status != Status::Done {
        // Stopped, or its change was held back. What was asked is still open, and is taken up again once it goes on.
        e.update(id, |r| {
            forget(r);
            // The user stopped it, and it stays that way until they say something.
            r.auto_held |= r.care && r.status == Status::Stopped;
        });
        return;
    }
    if !r.caring {
        return;
    }
    if may(&r) && r.asked.iter().all(|a| a.answer.is_none()) {
        e.hand_back(id, "It left the review comments without an answer.");
    }
    deliver(e, id).await;
}

/// Post the answers. The round only counts as done after that, so that nothing else happens to the pull request before,
/// and closing the app doesn't lose them. What can't be posted is tried again at the next look.
async fn deliver(e: &Engine, id: &str) {
    // Nobody else posts them meanwhile, and no message from the user changes what they should say.
    let _hold = loop {
        match e.reserve(id) {
            Ok(hold) => break hold,
            Err(_) if e.get_run(id).is_ok_and(|r| r.caring && !r.active()) => tokio::time::sleep(Duration::from_millis(200)).await,
            Err(_) => return,
        }
    };
    let Ok(r) = e.get_run(id) else { return };
    if r.status != Status::Done || r.auto_held && !r.caring {
        return;
    }
    let failed = post(e, id, &r).await;
    let tries = if failed.is_some() { r.care_tries + 1 } else { 0 };
    let (left, why) = failed.unwrap_or_default();
    e.update(id, |now| {
        // What it left out is asked again.
        now.care_seen.retain(|s| !r.asked.iter().any(|a| a.answer.is_none() && a.last == *s));
        now.caring = false;
        now.care_tries = tries;
        now.asked = left;
    });
    if tries == 1 {
        e.say(id, "error", format!("Not every answer to the reviewers could be posted: {why} Tota tries again."));
    } else if tries >= MAX_TRIES {
        e.hand_back(id, &format!("Its answers to the reviewers could not be posted: {why}"));
    }
}

/// The answers that could not be posted, and why.
async fn post(e: &Engine, id: &str, r: &Run) -> Option<(Vec<Ask>, String)> {
    let answers: Vec<&Ask> = r.asked.iter().filter(|a| a.answer.is_some()).collect();
    let (Some(pr), false) = (&r.pr, answers.is_empty()) else { return None };
    let repo = Path::new(&r.workspace);
    // Someone may have settled or added something meanwhile.
    let now = match integrations::talks(e, &pr.url, repo).await {
        Ok(now) => now,
        Err(why) => return Some((answers.into_iter().cloned().collect(), why)),
    };
    let (mut said, mut done, mut left, mut reason) = (0, 0, vec![], String::new());
    for a in answers {
        let (Some((text, settled)), Some(t)) = (&a.answer, now.iter().find(|t| t.id == a.thread)) else { continue };
        let settle = *settled && !a.whole && t.last == a.last;
        match integrations::answer(e, &pr.url, t, text, settle, repo).await {
            Ok(resolved) => {
                said += 1;
                done += usize::from(resolved);
            }
            Err(why) => {
                left.push(a.clone());
                reason = why;
            }
        }
    }
    if said > 0 {
        e.audit("answer_comments", &pr.url, Some(id));
        let resolved = if done > 0 { format!(" and resolved {done}") } else { String::new() };
        e.say(id, "info", format!("Answered {said} review comment{}{resolved}.", if said == 1 { "" } else { "s" }));
    }
    (!left.is_empty()).then_some((left, reason))
}

/// This round did not come to its end, or the user said something new before its answers were posted. What was asked
/// counts as new again.
pub fn forget(r: &mut Run) {
    if r.caring || !r.asked.is_empty() {
        r.care_seen.retain(|s| !r.asked.iter().any(|a| a.last == *s));
        r.asked.clear();
        r.caring = false;
        r.unsent.retain(|t| !t.starts_with(HEAD));
    }
}

/// The app closed during a round. Nobody was asked anything, so it starts over by itself.
pub fn picks_up(r: &mut Run) -> bool {
    let again = r.caring && r.follows() && r.pr.as_ref().is_some_and(|p| p.state == "OPEN");
    forget(r);
    if again {
        r.auto_sha = None;
        r.status = Status::Done;
    }
    again
}

/// Someone added commits, such as with "Update branch" on GitHub: go on from there. Only when the task's copy has
/// nothing that is not on the pull request yet, and nothing was taken away from it.
pub async fn catch_up(e: &Engine, id: &str) -> Result<(), String> {
    let r = e.get_run(id)?;
    let (Some(pr), Some(wt), Some(mine)) = (&r.pr, &r.worktree, r.published_sha.as_ref().or(r.onto.as_ref().map(|o| &o.sha))) else { return Ok(()) };
    let (repo, wt) = (Path::new(&r.workspace), Path::new(wt));
    let Some(head) = integrations::pr_head(e, &pr.url, repo).await.filter(|h| h != mine) else { return Ok(()) };
    let branch = r.onto.as_ref().map(|o| o.branch.clone()).or(r.branch.clone()).unwrap_or_default();
    let _hold = e.reserve(id)?;
    let own = r.branch.clone().unwrap_or_default();
    if !git::fetch_onto(repo, wt, &branch, &own, mine, &head).await? {
        return Ok(());
    }
    let tree = git::tree_of(repo, &head).await?;
    e.update(id, |r| {
        r.published_sha = Some(head.clone());
        // What it changes from here on is counted from there.
        (r.base_sha, r.head_sha) = (Some(head.clone()), Some(head.clone()));
        r.settled_tree = Some(tree);
    });
    e.say(id, "info", "Took over the newest commits of the pull request.");
    Ok(())
}

pub fn guidance(r: &Run) -> String {
    if !may(r) {
        return String::new();
    }
    let ids: Vec<&str> = r.asked.iter().map(|a| a.n.as_str()).collect();
    unmarked(&format!("Tota looks after the pull request, and the user is not watching. Before you finish, call {TOOL} for these review comments: {}.\n", ids.join(", ")))
}
