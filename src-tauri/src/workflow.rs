//! The user's workflows: what a task goes through before its pull request.
//!
//! The ones Tota brings are written here. Only what the user changed is saved, so
//! the rest gets better with Tota. A task keeps the workflow it started with.
//! Whatever is in one, it never lets a task do more, and it always comes to an end.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::flow::{State, Step};
use crate::store::Config;
use crate::util::truncate;

/// What the project uses for new tasks.
pub const USUAL: &str = "usual";
pub const NONE: &str = "none";
const MAX: usize = 20;
const MAX_REVIEWS: usize = 5;
pub const MAX_ROUNDS: u32 = 5;
/// Names of steps that are no review.
const FIXED: [&str; 6] = ["plan", "reproduce", "code", "test", "fix", "pr"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Workflow {
    pub id: String,
    pub name: String,
    /// bug: it is shown with a failing test before the fix. Anything else: it starts with a plan.
    pub start: String,
    /// For the agent that does the work.
    pub notes: String,
    /// Run the project's check.
    pub test: bool,
    /// Each by an agent of its own that has not seen the conversation, one after the other.
    pub reviews: Vec<Review>,
    /// How often it goes back to fix something before the user is asked.
    pub rounds: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Review {
    pub id: String,
    pub name: String,
    /// What to look at besides, or above all.
    pub notes: String,
    /// `provider/model`. Empty: the task's own.
    pub model: String,
}

/// Tota's own. The window reads the same file.
const BUILTIN: &str = include_str!("../../src/lib/workflows.json");

/// Also what a task without one of its own gets, so that nothing goes unchecked by accident.
impl Default for Workflow {
    fn default() -> Self {
        let review = Review { id: "review".into(), name: "Review".into(), ..Default::default() };
        Workflow { id: "feature".into(), name: "Feature".into(), start: "plan".into(), notes: String::new(), test: true, reviews: vec![review], rounds: 3 }
    }
}

impl Workflow {
    pub fn is_bug(&self) -> bool {
        self.start == "bug"
    }

    pub fn steps(&self) -> Vec<Step> {
        let mut all: Vec<(&str, &str)> = if self.is_bug() { vec![("reproduce", "Reproduce"), ("fix", "Fix")] } else { vec![("plan", "Plan"), ("code", "Code")] };
        if self.test {
            all.push(("test", if self.is_bug() { "Test" } else { "Run and test" }));
        }
        all.extend(self.reviews.iter().map(|r| (r.id.as_str(), r.name.as_str())));
        if !self.is_bug() && (self.test || !self.reviews.is_empty()) {
            all.push(("fix", "Fix"));
        }
        all.push(("pr", "Pull request"));
        all.into_iter().map(|(id, name)| Step { id: id.into(), name: name.into(), state: State::Todo, note: String::new() }).collect()
    }

    /// As it is kept: complete, and within bounds.
    fn tidy(mut self) -> Self {
        let line = |s: &str, most: usize| truncate(&s.split_whitespace().collect::<Vec<_>>().join(" "), most);
        self.name = line(&self.name, 40);
        if self.name.is_empty() {
            self.name = "Workflow".into();
        }
        self.start = if self.is_bug() { "bug" } else { "plan" }.into();
        self.notes = truncate(self.notes.trim(), 8000);
        // That the bug is gone is something Tota has to see.
        self.test |= self.is_bug();
        self.rounds = self.rounds.clamp(1, MAX_ROUNDS);
        self.reviews.truncate(MAX_REVIEWS);
        let mut taken: HashSet<String> = FIXED.map(String::from).into();
        for r in &mut self.reviews {
            r.name = line(&r.name, 30);
            if r.name.is_empty() {
                r.name = "Review".into();
            }
            (r.notes, r.model) = (truncate(r.notes.trim(), 8000), r.model.trim().into());
            r.id = free(&r.id, "review", &taken);
            taken.insert(r.id.clone());
        }
        self
    }
}

/// This id, or a new one if it is no good or taken.
fn free(id: &str, base: &str, taken: &HashSet<String>) -> String {
    if crate::store::valid_id(id) && !taken.contains(id) {
        return id.into();
    }
    (1..).map(|n| if n == 1 { base.to_string() } else { format!("{base}-{n}") }).find(|i| !taken.contains(i)).expect("numbers don't end")
}

pub fn builtin() -> Vec<Workflow> {
    serde_json::from_str(BUILTIN).expect("checked by a test")
}

/// Tota's own, with what the user changed, and then the user's.
pub fn all(c: &Config) -> Vec<Workflow> {
    let base = builtin();
    let own = c.workflows.iter().filter(|w| !base.iter().any(|b| b.id == w.id)).cloned();
    base.iter().map(|b| c.workflows.iter().find(|w| w.id == b.id).unwrap_or(b).clone()).chain(own).collect()
}

/// What this name stands for in a project. None: no workflow.
pub fn find(c: &Config, workspace: &str, id: &str) -> Option<Workflow> {
    let id = if id == USUAL { c.workspaces.get(workspace).map_or("", |w| w.workflow.as_str()) } else if id.is_empty() { NONE } else { id };
    if id == NONE {
        return None;
    }
    // One that is gone, as a routine may still name it, is no reason to check nothing.
    let mut all = all(c);
    let at = all.iter().position(|w| w.id == id).unwrap_or(0);
    Some(all.swap_remove(at))
}

pub fn tidy(all: &mut Vec<Workflow>) {
    let mut taken = HashSet::from([NONE.to_string(), USUAL.to_string(), "ask".into(), "review".into()]);
    let mut kept = vec![];
    for mut w in std::mem::take(all).into_iter().take(MAX) {
        w.id = free(&w.id, "workflow", &taken);
        taken.insert(w.id.clone());
        kept.push(w.tidy());
    }
    // One that is as Tota brings it stays up to date with it.
    let base = builtin();
    kept.retain(|w| !base.contains(w));
    *all = kept;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::WorkspaceConfig;

    fn names(w: &Workflow) -> Vec<String> {
        w.steps().into_iter().map(|s| s.id).collect()
    }

    #[test]
    fn tota_brings_a_feature_first_and_as_it_would_be_kept() {
        assert_eq!(builtin()[0], Workflow::default());
        assert!(builtin().into_iter().all(|w| w.clone().tidy() == w));
    }

    #[test]
    fn steps_follow_from_what_is_in_it() {
        assert_eq!(names(&builtin()[0]), ["plan", "code", "test", "review", "fix", "pr"]);
        assert_eq!(names(&builtin()[1]), ["reproduce", "fix", "test", "review", "pr"]);
        let bare = Workflow { test: false, reviews: vec![], ..Default::default() };
        assert_eq!(names(&bare), ["plan", "code", "pr"]);
        assert!(Workflow { start: "bug".into(), ..bare }.tidy().test);
    }

    #[test]
    fn what_is_saved_is_complete_and_bounded() {
        let r = |id: &str| Review { id: id.into(), name: " My  check ".into(), ..Default::default() };
        let odd = Workflow { id: "../x".into(), name: " ".into(), start: "?".into(), rounds: 99, reviews: vec![r("test"), r("a"), r("a"), r(""), r("b"), r("c")], ..Default::default() };
        let mut all = vec![odd.clone(), odd, builtin()[0].clone(), Workflow { id: "none".into(), ..Default::default() }];
        tidy(&mut all);
        assert_eq!(all.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["workflow", "workflow-2", "workflow-3"]);
        let w = &all[0];
        assert_eq!((w.name.as_str(), w.start.as_str(), w.rounds, w.reviews.len()), ("Workflow", "plan", MAX_ROUNDS, 5));
        assert_eq!(w.reviews.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["review", "a", "review-2", "review-3", "b"]);
        assert_eq!(w.reviews[0].name, "My check");
        let once = all.clone();
        tidy(&mut all);
        assert_eq!(all, once);
    }

    #[test]
    fn a_name_always_means_something_safe() {
        let mut c = Config::default();
        let mine = Workflow { id: "mine".into(), name: "Mine".into(), ..Default::default() };
        c.workflows = vec![Workflow { rounds: 1, ..Default::default() }, mine];
        assert_eq!(all(&c).iter().map(|w| w.name.as_str()).collect::<Vec<_>>(), ["Feature", "Bug fix", "Mine"]);
        let id = |c: &Config, w: &str| find(c, "/p", w).map(|w| (w.id, w.rounds));
        assert_eq!(id(&c, USUAL), Some(("feature".into(), 1)));
        assert_eq!((id(&c, ""), id(&c, NONE)), (None, None));
        assert_eq!(id(&c, "gone").unwrap().0, "feature");
        c.workspaces.insert("/p".into(), WorkspaceConfig { workflow: "mine".into(), ..Default::default() });
        assert_eq!(id(&c, USUAL).unwrap().0, "mine");
        c.workspaces.insert("/p".into(), WorkspaceConfig { workflow: NONE.into(), ..Default::default() });
        assert_eq!(id(&c, USUAL), None);
    }
}
