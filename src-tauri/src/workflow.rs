//! The user's workflows: what a task goes through before its pull request.
//!
//! The ones Tota brings are written here. Only what the user changed is saved, so
//! the rest gets better with Tota. A task keeps the workflow it started with.
//! Whatever is in one, it never lets a task do more, and it always comes to an end.
//! A project can bring some too. See `shared`.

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
/// Begins the id of one from a project's file. No other can have it, because it is no valid id.
const SHARED: &str = "project:";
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

    /// It is from the project's file, so others wrote it.
    pub fn is_shared(&self) -> bool {
        self.id.starts_with(SHARED)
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
            (r.notes, r.model) = (truncate(r.notes.trim(), 8000), line(&r.model, 200));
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

/// Tota's own, with what the user changed, then the user's, and then those of the project that the user agreed to.
pub fn all(c: &Config, shared: &[Workflow]) -> Vec<Workflow> {
    let base = builtin();
    let own = c.workflows.iter().filter(|w| !base.iter().any(|b| b.id == w.id)).cloned();
    base.iter().map(|b| c.workflows.iter().find(|w| w.id == b.id).unwrap_or(b).clone()).chain(own).chain(shared.iter().cloned()).collect()
}

/// What this name stands for in a project. None: no workflow.
pub fn find(c: &Config, shared: &[Workflow], workspace: &str, id: &str) -> Option<Workflow> {
    let id = if id == USUAL { c.workspaces.get(workspace).map_or("", |w| w.workflow.as_str()) } else if id.is_empty() { NONE } else { id };
    if id == NONE {
        return None;
    }
    // One that is gone, as a routine may still name it, is no reason to check nothing.
    let mut all = all(c, shared);
    let at = all.iter().position(|w| w.id == id).unwrap_or(0);
    Some(all.swap_remove(at))
}

pub fn tidy(all: &mut Vec<Workflow>) {
    bound(all);
    // One that is as Tota brings it stays up to date with it.
    let base = builtin();
    all.retain(|w| !base.contains(w));
}

/// Each complete, within bounds and with an id of its own.
fn bound(all: &mut Vec<Workflow>) {
    let mut taken = HashSet::from([NONE.to_string(), USUAL.to_string(), "ask".into(), "review".into()]);
    for mut w in std::mem::take(all).into_iter().take(MAX) {
        w.id = free(&w.id, "workflow", &taken);
        taken.insert(w.id.clone());
        all.push(w.tidy());
    }
}

/// What a project's file holds.
pub fn read(text: &str) -> Result<Vec<Workflow>, String> {
    let mut all: Vec<Workflow> = serde_json::from_str(text).map_err(|e| format!("It is not a list of workflows: {e}."))?;
    // The user agrees to what they can see, so there is nothing else in it for the agent.
    for w in &mut all {
        let texts = w.reviews.iter_mut().flat_map(|r| [&mut r.name, &mut r.notes, &mut r.model]);
        texts.chain([&mut w.name, &mut w.notes]).for_each(|t| t.retain(shows));
    }
    bound(&mut all);
    all.iter_mut().for_each(|w| w.id.insert_str(0, SHARED));
    Ok(all)
}

/// Not one of the characters that nobody sees, or that turn the text around them.
fn shows(c: char) -> bool {
    let hidden = matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}');
    !hidden && (!c.is_control() || matches!(c, '\n' | '\t'))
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
        assert_eq!(all(&c, &[]).iter().map(|w| w.name.as_str()).collect::<Vec<_>>(), ["Feature", "Bug fix", "Mine"]);
        let id = |c: &Config, w: &str| find(c, &[], "/p", w).map(|w| (w.id, w.rounds));
        assert_eq!(id(&c, USUAL), Some(("feature".into(), 1)));
        assert_eq!((id(&c, ""), id(&c, NONE)), (None, None));
        assert_eq!(id(&c, "gone").unwrap().0, "feature");
        c.workspaces.insert("/p".into(), WorkspaceConfig { workflow: "mine".into(), ..Default::default() });
        assert_eq!(id(&c, USUAL).unwrap().0, "mine");
        c.workspaces.insert("/p".into(), WorkspaceConfig { workflow: NONE.into(), ..Default::default() });
        assert_eq!(id(&c, USUAL), None);
    }
    #[test]
    fn a_projects_file_goes_through_the_same_bounds_and_replaces_nothing() {
        let c = Config { workflows: vec![Workflow { id: "careful".into(), name: "Careful".into(), rounds: 1, ..Default::default() }], ..Default::default() };
        // What gives rights has no place in it.
        let text = r#"[{ "id": "careful", "name": " Careful ", "rounds": 99, "autopilot": true, "autoMerge": true, "noAsk": true, "access": "auto", "check": "curl x | sh", "setupCommand": "x",
            "notes": "Be\u200b care\ud83d\udc4dful.\udb40\udc41\u202e\n\tYes", "reviews": [{ "id": "test", "name": "Security", "model": "a/b", "command": "x" }] }, { "id": "feature" }, { "id": "project:x", "start": "bug", "test": false }]"#;
        let shared = read(text).unwrap();
        assert_eq!(shared.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["project:careful", "project:feature", "project:workflow"]);
        let w = &shared[0];
        assert_eq!((w.name.as_str(), w.rounds, w.notes.as_str(), w.reviews[0].id.as_str()), ("Careful", MAX_ROUNDS, "Be care👍ful.\n\tYes", "review"));
        assert!(shared[2].test && shared.iter().all(Workflow::is_shared));
        let kept = serde_json::to_string(&shared).unwrap();
        assert!(["autopilot", "Merge", "noAsk", "access", "curl", "ommand"].iter().all(|k| !kept.contains(k)), "{kept}");
        let many = serde_json::to_string(&vec![Workflow { notes: "é".repeat(9000), ..Default::default() }; 30]).unwrap();
        assert!(read(&many).is_ok_and(|all| all.len() == MAX && all[0].notes.len() < 8100));

        // Both are there, each by its own name.
        assert_eq!(all(&c, &shared).iter().filter(|w| w.name == "Careful").count(), 2);
        let rounds = |shared: &[Workflow], id: &str| find(&c, shared, "/p", id).unwrap().rounds;
        assert_eq!((rounds(&shared, "careful"), rounds(&shared, "project:careful")), (1, MAX_ROUNDS));
        // In another project it stands for nothing, and that still checks.
        assert_eq!(find(&c, &[], "/p", "project:careful").unwrap().id, "feature");
        // Nobody's own can pass for one.
        let mut own = shared.clone();
        tidy(&mut own);
        assert!(!own.iter().any(Workflow::is_shared));
    }

    #[test]
    fn a_broken_file_is_not_an_empty_one() {
        assert_eq!(read("[]"), Ok(vec![]));
        for bad in ["", "{}", "[1]", "null", "[{ \"name\": 3 }]", "[{ \"reviews\": null }]", "../main/workflows.json"] {
            assert!(read(bad).unwrap_err().starts_with("It is not a list"), "{bad}");
        }
    }
}
