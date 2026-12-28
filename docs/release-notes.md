**New since beta 1** (beta 2 was not published)
- **A running task can stop asking.** Choose **Don't ask** under the message box at any time, or **Don't ask again** on an approval. It still asks before anything reaches beyond the task's copy.
- **Waiting for your review** has its own section on Today.
- **Slack** shows only messages that mention you, also in each project's inbox.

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
npm install -g @earendil-works/pi-coding-agent
```

**The first start**

These builds are not signed with a paid certificate yet, so your system warns you once.
- **macOS:** open Tota, close the warning, then choose **Open Anyway** in System Settings, Privacy & Security.
- **Windows:** choose **More info**, then **Run anyway**.

`SHA256SUMS` lets you check that a file is the one built here.

**Good to know**
- Only macOS has a sandbox. On Windows and Linux, commands run with your own permissions. Read [what Tota does and doesn't protect against](https://github.com/alaminopu/tota/blob/main/docs/safety.md).
- It works while the app is open, and does not update itself: come back here for new versions.
- Slack, Jira, GitLab, Sentry, Linear and calendars are tested against stand-ins, and hardly with real accounts yet.
