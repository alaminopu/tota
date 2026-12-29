//! Looking after an open pull request until it is merged: the task behind it takes up what reviewers write, pushes
//! what it changes and answers each comment. It also settles conflicts with the branch it goes to. Whether that settles it is for the reviewer to say, so Tota never
//! resolves one. Failing checks go the way they go on
//! Autopilot, see `Engine::follow_pr`.

use crate::engine::{Engine, unmarked, untrusted_block};
use crate::git;
use crate::integrations::{self, Talk};
use crate::proposals::reply;
use crate::store::{Ask, Join, Run, Status, Watch};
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
/// How long it waits after the task failed, each time in a row. A model can be out of reach for a while.
const AGAIN_MS: [u64; 3] = [5 * 60_000, 30 * 60_000, 2 * 3_600_000];
const HEAD: &str = "Reviewers commented on the pull request.";
const JOINED: &str = "The pull request conflicts with the branch it goes to.";

/// Whether this is a round about review comments, which ends with answers to them.
pub fn may(r: &Run) -> bool {
    r.caring && !r.asked.is_empty()
}

/// What a look at the comments came to.
pub enum Now {
    /// Nobody waits for an answer.
    Quiet,
    /// Someone does or may, and why nothing else should happen now.
    Busy(Watch),
}

pub fn fine(text: impl Into<String>) -> Watch {
    Watch { text: text.into(), at: now_ms(), trouble: false }
}
pub fn trouble(text: impl Into<String>) -> Watch {
    Watch { trouble: true, ..fine(text) }
}

/// Why the task's copy could not take over new commits.
pub enum Miss {
    /// Try again at the next look.
    Later(String),
    /// Only the user can tell what should happen.
    Stop(String),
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
        (r.care_tries, r.care_fails, r.care_after) = (0, 0, 0);
        r.watch = None;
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
            if matches!(r.status, Status::Stopped | Status::Error) || r.status == Status::Review && r.join.is_some() {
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
    if e.paused() {
        return Now::Busy(trouble("Everything is paused."));
    }
    if r.caring || r.active() || e.held(id) {
        return Now::Busy(fine("Working on it."));
    }
    if r.status != Status::Done {
        return Now::Busy(trouble(if r.status == Status::Review { "Its last change waits for you." } else { "The task stopped before it was done. Write to it to go on." }));
    }
    if !r.asked.is_empty() {
        deliver(e, id).await;
        return Now::Busy(fine("Posting its answers."));
    }
    if r.care_after > now_ms() {
        return Now::Busy(trouble(format!("The task failed. It tries again in {} min.", (r.care_after - now_ms()).div_ceil(60_000))));
    }
    // Its copy is in the middle of a merge, which comes first.
    if r.join.is_some() {
        return Now::Quiet;
    }
    let repo = Path::new(&r.workspace);
    let talks = match integrations::talks(e, &pr.url, &r.care_seen, repo).await {
        Ok(talks) => talks,
        Err(why) => return Now::Busy(trouble(format!("The comments could not be read: {why}"))),
    };
    let new: Vec<Talk> = talks.into_iter().filter(|t| !t.answered && !r.care_seen.contains(&t.last)).collect();
    if new.is_empty() {
        return Now::Quiet;
    }
    if new.iter().any(|t| now_ms().saturating_sub(t.at) < WAIT_MS) {
        return Now::Busy(fine("There are new comments. It starts once nobody has written for two minutes."));
    }
    if r.care_rounds >= MAX_ROUNDS {
        return Now::Busy(e.hand_back(id, &format!("It answered reviewers {MAX_ROUNDS} times, and there are new comments.")));
    }
    if let Err(miss) = catch_up(e, id).await {
        return Now::Busy(missed(e, id, miss));
    }
    // Over today's limit it goes on tomorrow.
    if let Err(why) = e.check_task(id) {
        return Now::Busy(trouble(format!("There are new comments. {why}")));
    }
    let asked: Vec<Ask> = new.iter().take(AT_ONCE).enumerate().map(|(i, t)| Ask { n: format!("c{}", i + 1), thread: t.id.clone(), last: t.last.clone(), whole: t.whole, reply: None }).collect();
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
    Now::Busy(fine("Working on the review comments."))
}

pub fn missed(e: &Engine, id: &str, miss: Miss) -> Watch {
    match miss {
        Miss::Later(why) => trouble(format!("The newest commits could not be fetched: {why}")),
        Miss::Stop(why) => e.hand_back(id, &why),
    }
}

/// How many comments still wait for their reviewer to resolve them.
pub async fn unresolved(e: &Engine, r: &Run, url: &str) -> Result<usize, String> {
    Ok(integrations::talks(e, url, &r.care_seen, Path::new(&r.workspace)).await?.iter().filter(|t| !t.whole).count())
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

Tota pushes what you change to the pull request as one commit, so the title in submit_evidence should say what was addressed. Then it posts your answers in the user's name. The reviewer decides whether that settles a comment, so none is resolved. Don't push, post or resolve anything yourself.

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
        if !a["reply"].is_string() || text.chars().count() > MAX_REPLY {
            return Err(format!("The reply to {n} has to be a text of at most {MAX_REPLY} characters."));
        }
        if crate::proposals::secret(e, text) {
            return Err(format!("The reply to {n} looks like it contains a password or key. Take it out."));
        }
        given.push((n.to_string(), text.to_string()));
    }
    if given.is_empty() {
        return Err("Give an answer for at least one comment.".into());
    }
    let left = e.update(id, |r| {
        for (n, a) in given {
            r.asked.iter_mut().filter(|q| q.n == n).for_each(|q| q.reply = Some(a.clone()));
        }
        r.asked.iter().filter(|q| q.reply.is_none()).map(|q| q.n.clone()).collect::<Vec<_>>()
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
        if let Some(wait) = AGAIN_MS.get(r.care_fails as usize).filter(|_| r.caring) {
            // It starts over from what it has, once the time is up.
            e.update(id, |r| {
                forget(r);
                (r.care_fails, r.care_after) = (r.care_fails + 1, now_ms() + wait);
                (r.auto_rounds, r.auto_sha, r.status) = (r.auto_rounds.saturating_sub(1), None, Status::Done);
                r.watch = Some(trouble(format!("The task failed. It tries again in {} min.", wait / 60_000)));
            });
            e.say(id, "info", format!("Tota tries again in {} min.", wait / 60_000));
            return;
        }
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
    // It works again, whoever asked.
    if r.care_fails > 0 || r.care_after > 0 {
        e.update(id, |r| (r.care_fails, r.care_after) = (0, 0));
    }
    if !r.caring {
        return;
    }
    if r.join.is_some() && e.changes(id, true).await.is_ok_and(|c| c.files.is_empty()) {
        // Its files are the same as there. Whether an empty pull request is any use is for the user to say.
        e.hand_back(id, "With the conflicts settled, the pull request changes nothing that is not on the branch it goes to already. You may want to close it.");
    }
    if may(&r) && r.asked.iter().all(|a| a.reply.is_none()) {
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
        now.care_seen.retain(|s| !r.asked.iter().any(|a| a.reply.is_none() && a.last == *s));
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
    let answers: Vec<&Ask> = r.asked.iter().filter(|a| a.reply.as_ref().is_some_and(|t| !t.is_empty())).collect();
    let (Some(pr), false) = (&r.pr, answers.is_empty()) else { return None };
    let repo = Path::new(&r.workspace);
    // Someone may have settled or added something meanwhile.
    let now = match integrations::talks(e, &pr.url, &r.care_seen, repo).await {
        Ok(now) => now,
        Err(why) => return Some((answers.into_iter().cloned().collect(), why)),
    };
    let (mut said, mut left, mut reason) = (0, vec![], String::new());
    for a in answers {
        let (Some(text), Some(t)) = (&a.reply, now.iter().find(|t| t.id == a.thread && !t.answered)) else { continue };
        match integrations::answer(e, &pr.url, t, text, repo).await {
            Ok(link) => {
                said += 1;
                if let Some(link) = link {
                    e.update(id, |r| r.care_seen.push(link));
                }
            }
            Err(why) => {
                left.push(a.clone());
                reason = why;
            }
        }
    }
    if said > 0 {
        e.audit("answer_comments", &pr.url, Some(id));
        e.say(id, "info", format!("Answered {said} review comment{}.", if said == 1 { "" } else { "s" }));
    }
    (!left.is_empty()).then_some((left, reason))
}

/// This round did not come to its end, or the user said something new before its answers were posted. What was asked
/// counts as new again.
pub fn forget(r: &mut Run) {
    r.unsent.retain(|t| !t.starts_with(JOINED));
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
pub async fn catch_up(e: &Engine, id: &str) -> Result<(), Miss> {
    let r = e.get_run(id).map_err(Miss::Later)?;
    let (Some(pr), Some(wt), Some(mine)) = (&r.pr, &r.worktree, r.published_sha.as_ref().or(r.onto.as_ref().map(|o| &o.sha))) else { return Ok(()) };
    let (repo, wt) = (Path::new(&r.workspace), Path::new(wt));
    let Some(head) = integrations::pr_head(e, &pr.url, repo).await.filter(|h| h != mine) else { return Ok(()) };
    let branch = r.onto.as_ref().map(|o| o.branch.clone()).or(r.branch.clone()).unwrap_or_default();
    let _hold = e.reserve(id).map_err(Miss::Later)?;
    // Another look was faster, and the copy has them already.
    if e.get_run(id).map_err(Miss::Later)?.published_sha != r.published_sha {
        return Ok(());
    }
    git::fetch_branch(repo, &branch).await.map_err(Miss::Later)?;
    let own = r.branch.clone().unwrap_or_default();
    if !git::move_onto(repo, wt, &own, mine, &head).await.map_err(Miss::Stop)? {
        return Ok(());
    }
    let tree = git::tree_of(repo, &head).await.map_err(Miss::Stop)?;
    e.update(id, |r| {
        r.published_sha = Some(head.clone());
        // What it changes from here on is counted from there.
        (r.base_sha, r.head_sha) = (Some(head.clone()), Some(head.clone()));
        r.settled_tree = Some(tree);
    });
    e.say(id, "info", "Took over the newest commits of the pull request.");
    Ok(())
}

/// The pull request can't be merged: bring in what is new on the branch it goes to, and have the agent settle the
/// conflicts. What comes of it is one commit with both sides, so nothing is ever pushed by force.
pub async fn combine(e: &Arc<Engine>, id: &str) -> Watch {
    let Ok(r) = e.get_run(id) else { return fine("") };
    let Some(pr) = &r.pr else { return fine("") };
    let base = if pr.base.is_empty() { "the branch it goes to".to_string() } else { format!("`{}`", pr.base) };
    if !r.care {
        return trouble(format!("It conflicts with {base}. Choose Look after it to have Tota settle that."));
    }
    if r.care_rounds >= MAX_ROUNDS {
        return e.hand_back(id, &format!("It conflicts with {base}, and Tota went on by itself {MAX_ROUNDS} times already."));
    }
    if let Err(why) = e.check_task(id) {
        return trouble(format!("It conflicts with {base}. {why}"));
    }
    // After a round that was cut off, its copy has it already.
    if r.join.is_none() {
        if let Err(miss) = catch_up(e, id).await {
            return missed(e, id, miss);
        }
        match bring_in(e, id, &pr.base).await {
            Ok(true) => {}
            Ok(false) => return fine(format!("Waits until {} sees that it no longer conflicts.", if crate::gitlab::is_mr(&pr.url) { "GitLab" } else { "GitHub" })),
            Err(miss) => return missed(e, id, miss),
        }
    } else if let Err(miss) = keep_up(e, id).await {
        return missed(e, id, miss);
    }
    let Some(join) = e.get_run(id).ok().and_then(|r| r.join) else { return fine("Working on it.") };
    let text = crate::desk::with_notes(&e.config(), &r.workspace, "ownPrs", settle(&pr.base, &join));
    e.go_on(id, &format!("The pull request conflicts with {base}. Tota is settling that."), |r| {
        if !r.care || r.auto_held || r.join.is_none() {
            return false;
        }
        r.care_rounds += 1;
        (r.auto_rounds, r.auto_sha) = (0, None);
        r.unsent.push(text);
        true
    });
    fine("Settling the conflicts.")
}

/// Someone pushed to the pull request in the middle of a merge: add that to it, and keep what is settled already.
async fn keep_up(e: &Engine, id: &str) -> Result<(), Miss> {
    let r = e.get_run(id).map_err(Miss::Later)?;
    let (Some(pr), Some(wt), Some(mine), Some(join)) = (&r.pr, &r.worktree, &r.published_sha, &r.join) else { return Ok(()) };
    let (repo, wt) = (Path::new(&r.workspace), Path::new(wt));
    let Some(head) = integrations::pr_head(e, &pr.url, repo).await.filter(|h| h != mine) else { return Ok(()) };
    let _hold = e.reserve(id).map_err(Miss::Later)?;
    let branch = r.onto.as_ref().map(|o| o.branch.clone()).or(r.branch.clone()).unwrap_or_default();
    git::fetch_branch(repo, &branch).await.map_err(Miss::Later)?;
    if git::contains(repo, mine, &head).await {
        // GitHub's answer is older than what was pushed last.
        return Ok(());
    }
    if !git::contains(repo, &head, mine).await {
        return Err(Miss::Stop("Someone rewrote the pull request's branch, so the task's copy no longer fits it.".into()));
    }
    // The merge as it stands now, only to add the new commits to it.
    let now = e.tree_now(&r).await.map_err(Miss::Stop)?;
    let half = git::commit(repo, &now, &[mine, &join.sha], "Merge in progress", "").await.map_err(Miss::Stop)?;
    let (tree, more) = git::merged(repo, &half, &head).await.map_err(Miss::Stop)?;
    git::put_tree(repo, wt, &half, &tree).await.map_err(Miss::Stop)?;
    e.update(id, |r| {
        r.published_sha = Some(head);
        if let Some(j) = &mut r.join {
            j.tree = tree;
            j.files.extend(more);
            j.files.sort();
            j.files.dedup();
        }
    });
    e.say(id, "info", "Took over the newest commits of the pull request.");
    Ok(())
}

/// False if there are none after all.
async fn bring_in(e: &Engine, id: &str, base: &str) -> Result<bool, Miss> {
    let _hold = e.reserve(id).map_err(Miss::Later)?;
    let r = e.get_run(id).map_err(Miss::Later)?;
    let (Some(wt), Some(mine)) = (&r.worktree, r.published_sha.clone().or(r.onto.as_ref().map(|o| o.sha.clone()))) else { return Err(Miss::Stop("The task has no copy of the pull request.".into())) };
    let (repo, wt) = (Path::new(&r.workspace), Path::new(wt));
    let sha = git::fetch_tip(repo, base).await.map_err(Miss::Later)?;
    let (tree, files) = git::merged(repo, &mine, &sha).await.map_err(Miss::Stop)?;
    if files.is_empty() {
        return Ok(false);
    }
    let join = Join { sha: sha.clone(), tree: tree.clone(), files };
    git::put_tree(repo, wt, &mine, &tree).await.map_err(Miss::Stop)?;
    e.update(id, |r| {
        r.join = Some(join);
        r.published_sha = Some(mine);
        // What it changes is what the pull request adds to that branch now.
        (r.base_sha, r.head_sha) = (Some(sha.clone()), Some(sha));
        (r.settled_tree, r.applied_tree) = (None, None);
    });
    Ok(true)
}

fn settle(base: &str, join: &Join) -> String {
    let files: Vec<String> = join.files.iter().map(|f| format!("- {}", if f.trim() == f { f.clone() } else { format!("{f:?}") })).collect();
    format!(
        "{JOINED} Tota has merged the newest commits of that branch into your copy, and these files have conflicts:

{}

1. Look at what each side wanted, for example with git log and git show {}.
2. Settle every conflict so that both sides keep working, and take out the conflict marks. A file that one side removed has no marks: decide whether it stays.
3. Change nothing else, and don't commit. The other new files are from that branch.
4. Run the checks that matter.

Tota pushes the result to the pull request as a merge commit, so the title in submit_evidence should say what was merged.",
        untrusted_block(&format!("the files that conflict with {}", if base.is_empty() { "it" } else { base }), &files.join("\n")),
        join.sha
    )
}

pub fn guidance(r: &Run) -> String {
    if !may(r) {
        return String::new();
    }
    let ids: Vec<&str> = r.asked.iter().map(|a| a.n.as_str()).collect();
    unmarked(&format!("Tota looks after the pull request, and the user is not watching. Before you finish, call {TOOL} for these review comments: {}.\n", ids.join(", ")))
}
