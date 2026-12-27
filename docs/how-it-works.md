# How it works

1. Open a git repository and describe a change.
2. Tota creates a git worktree on its own branch and runs `pi` there. Your files are not touched.
3. It asks you when it has a plan to approve, a question, a risky command or an edit to a sensitive file.
4. You read the diff and the checks that ran, then **apply** it to your working tree, **open a pull request**, ask for changes, or discard it.

If the changes differ from the ones you reviewed, applying and publishing are refused until you look again. A pull request gets one commit holding exactly what you reviewed, not the agent's own commits. Push hooks run as usual; commit hooks don't. If the task started from your uncommitted edits, the pull request includes them, and Tota shows you the full change first.

You can run tasks in several projects at once; the sidebar lists your projects and what is waiting in each.

Every task has an access level, next to its type: **Read only**, **Plan first** (you approve a plan before it edits) or **Edit**. Code starts on Edit, Review and Ask on Read only, and a finished read-only task can be switched in your next reply. A task that edits always works in its own copy.

**Inbox** starts tasks from Linear issues, pull requests and Slack messages. **Routines** start tasks on a schedule or when something new arrives, while the app is open. They never push or post.
