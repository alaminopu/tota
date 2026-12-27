# How it works

1. Open a git repository and describe a change.
2. Tota creates a git worktree on its own branch and runs `pi` there. Your files are not touched.
3. It asks you when it has a plan to approve, a question, a risky command or an edit to a sensitive file.
4. You read the diff and the checks that ran, then **apply** it to your working tree, **open a pull request**, ask for changes, or discard it.

If the changes differ from the ones you reviewed, applying and publishing are refused until you look again. A pull request gets one commit holding exactly what you reviewed, not the agent's own commits. Push hooks run as usual; commit hooks don't. If the task started from your uncommitted edits, the pull request includes them, and Tota shows you the full change first.

You can run tasks in several projects at once; the sidebar lists your projects and what is waiting in each.

Every task has an access level, next to its type: **Read only**, **Plan first** (you approve a plan before it edits), **Edit** or **Autopilot**. Code starts on Edit, Review and Ask on Read only, and a finished read-only task can be switched in your next reply. A task that edits always works in its own copy.

**Inbox** starts tasks from Linear issues, pull requests and Slack messages. **Routines** start tasks on a schedule or when something new arrives, while the app is open. They push only when you turn on Autopilot for them, and never post.

A task can also prepare something to send: a reply in the Slack thread it came from, a comment on its Linear issue, a new Linear or GitHub issue, or a review comment on the pull request it reviewed. You can edit it, and it goes out when you send it. The agent can't choose another thread or issue to write to.

## Autopilot

On Autopilot a task runs without plan approvals or questions, and Tota opens the pull request from the result. While the app is open, Tota then watches the checks. If they fail, the agent gets the logs, fixes the cause and pushes again, up to three times after each message from you.

It stops and hands the task back when:

- the change touches a sensitive file, may contain a credential, or is very large
- the pull request would include your own uncommitted changes
- the checks still fail after three attempts, or the agent finds nothing to change
- the task reaches its step limit or your daily spending limit

Risky commands, such as `sudo` or sending data to another server, are refused. Changes in connected services still ask you. Tasks a routine starts from a Slack message, issue or pull request still ask before each command, because other people wrote that text.

Merging is up to you, unless you turn on **Let Autopilot merge** for a project in Settings. It then merges once the checks pass and any required review is approved, and only the exact commit that was checked.
