<p align="center"><img src="src-tauri/icons/128x128.png" width="88" alt="" /></p>
<h1 align="center">Tota</h1>
<p align="center">Your work, already started. You keep the final say.</p>
<p align="center">
  <a href="https://alaminopu.github.io/tota/"><b>Live demo</b></a> ·
  <a href="https://github.com/alaminopu/tota/releases"><b>Download the beta</b></a> ·
  <a href="docs">Docs</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/today-dark.png" />
  <img src="docs/images/today.png" alt="Today in Tota: a recap of yesterday, what to follow up, and a plan for the day next to the calendar" />
</picture>

Tota is a desktop app that gathers your reviews, issues, mentions and meetings, and has a coding agent prepare the work. The agent works in its own copy of your project, and nothing goes out until you say so.

## What it does

- **Plans your morning.** A recap of what you did last, what to follow up on, and an order for today with a reason for each step.
- **Prepares what waits for you.** Pull requests get a written review, Slack mentions a draft reply, issues and errors a plan. You choose [how far it goes](docs/how-it-works.md#work-that-starts-by-itself) for each kind.
- **Checks its own work.** A task is planned, coded, tested and then reviewed by a second agent. What fails goes back to be fixed. The steps are [yours to change](docs/how-it-works.md).
- **Sees it through.** Apply the result to your files or open a pull request. **Look after it** fixes failed checks, answers review comments and settles conflicts until the pull request is merged or closed.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/task-dark.png" />
  <img src="docs/images/task.png" alt="A task in Tota: planned, coded and tested. The review found a problem, so it went back to be fixed" />
</picture>

And also:

| | |
| --- | --- |
| **Routines** | Start tasks on a schedule, or when a pull request, issue, error or Slack message arrives |
| **Sub-threads** | A task can ask or change something in another project, and goes on with the result |
| **Queue** | Line up tasks for a project, and they run one after the other |
| **Pages** | Ask for an explanation and get a page with diagrams. **Explain** makes one for a pull request |
| **Just ask** | “Every morning, fix failed builds” sets up the routine, once you agree |
| **At hand** | A shortcut starts a task from any app, and the menu bar shows what needs you |

It connects to [GitHub, GitLab, Linear, Jira, Sentry, Slack, calendars and any MCP server](docs/integrations.md).

## Get started

1. **[Download the beta](https://github.com/alaminopu/tota/releases)** for macOS, Windows or Linux, or [install it from source](docs/development.md#install-from-source). It is not signed with a paid certificate yet, so your system warns you once. The release says how to open it.
2. Install git, [Node.js](https://nodejs.org), the [GitHub CLI](https://cli.github.com) for pull requests, and [pi](https://github.com/earendil-works/pi), the open source agent that Tota runs:

   ```bash
   npm install -g @earendil-works/pi-coding-agent   # 1.12 or later
   ```

3. Open **Settings → Agent** and choose what does the work: the Claude Code you already have, a ChatGPT or GitHub Copilot plan, or an API key.

> [!NOTE]
> Tota is in beta, and works while the app runs. Only macOS has a sandbox: elsewhere, commands run with your own permissions. Read [what it does and doesn't protect against](docs/safety.md) first.

## Docs

[How it works](docs/how-it-works.md) · [Integrations](docs/integrations.md) · [Safety](docs/safety.md) · [Development](docs/development.md)

[MIT license](LICENSE)
