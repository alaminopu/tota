**New since beta 3**
- **Workflows.** A task goes through steps: plan, code, test, and a review by a second agent. What fails goes back to be fixed. Change the steps, or make your own, in Settings.
- **Your morning.** **Plan my day** starts with a recap of the last day you worked, what you decided and who to get back to.
- **Better reviews.** A review also says what a change means, what could break and what is missing. A second one goes through every point of the first.
- **Look after it.** Tota fixes failed checks, answers review comments and settles conflicts on a pull request until it is merged or closed.
- **Sub-threads and a queue.** A task can ask another project for something, and tasks can line up and run one after the other.
- **Pages.** Ask for an explanation and get a page with diagrams. **Explain** makes one for a pull request.
- **Ask Tota to change itself:** settings, routines, projects and connections. What gives it more freedom waits for your OK.
- **At hand.** A menu bar icon, a shortcut to start a task from any app, a terminal in every task, and pasted screenshots.
- **Faster and calmer.** On a Mac, tasks start with your project's packages and build files. The window uses less power while a task runs.

This is a beta: expect rough edges, and [report what goes wrong](https://github.com/alaminopu/tota/issues).

**What it does**
- Gathers your pull requests, issues, mentions, errors and meetings on one screen each morning, and prepares the work if you let it.
- Writes and reviews code in its own copy of your project. You read the diff, then apply it, open a pull request or discard it.
- Works with the Claude Code you already have, a ChatGPT or GitHub Copilot plan, or an API key.

**Install**

| | File |
|---|---|
| macOS, Apple silicon and Intel | `.dmg` |
| Windows | `-setup.exe` |
| Debian and Ubuntu | `.deb` |
| Other Linux | `.AppImage` |

You also need git, [Node.js](https://nodejs.org), the [GitHub CLI](https://cli.github.com) for pull requests, and pi, the open source agent that Tota runs:

```bash
npm install -g @earendil-works/pi-coding-agent   # 1.12 or later
```

**The first start**

These builds are not signed with a paid certificate yet, so your system warns you once.
- **macOS:** open Tota, close the warning, then choose **Open Anyway** in System Settings, Privacy & Security.
- **Windows:** choose **More info**, then **Run anyway**.

`SHA256SUMS` lets you check that a file is the one built here.

**Good to know**
- Only macOS has a sandbox. On Windows and Linux, commands run with your own permissions. Read [what Tota does and doesn't protect against](https://github.com/alaminopu/tota/blob/main/docs/safety.md).
- It works while the app runs, also with its window closed, and does not update itself: come back here for new versions.
- Slack, Jira, GitLab, Sentry, Linear and calendars are tested against stand-ins, and hardly with real accounts yet.
