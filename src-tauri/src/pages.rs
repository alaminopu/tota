//! Pages the agent makes to explain something, with diagrams. They show inside the task.
//! The extension keeps each next to the task's pictures. The window shows it in a frame that runs nothing and reaches nothing.

use crate::store::Run;

pub const TOOL: &str = "show_page";

/// Nobody looks at what a task prepares when it sets up a project.
pub fn may(r: &Run) -> bool {
    !r.sets_up
}

pub fn guidance(r: &Run) -> String {
    if !may(r) {
        return String::new();
    }
    let mut p = String::from(
        "show_page shows the user a page inside this task, with diagrams. Use it when they ask for an explanation, an overview, a comparison or a diagram, and a picture says it better than a few paragraphs. For anything short, just answer. Everything on it must come from what you read, not from what is likely.\n",
    );
    if r.mode == "review" {
        p += "In a review, make one before submit_review only if the change moves work between several parts, such as a new flow or state, and seeing it helps the user decide.\n";
    }
    p
}
