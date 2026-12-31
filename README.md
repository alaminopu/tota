<p align="center"><img src="src-tauri/icons/128x128.png" width="88" alt="" /></p>
<h1 align="center">Tota</h1>
<p align="center">Your work, already started. You keep the final say.</p>
<p align="center"><a href="https://alaminopu.github.io/tota/"><b>Try the live demo</b></a> · <a href="docs">Docs</a></p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/today-dark.png" />
  <img src="docs/images/today.png" alt="Today in Tota: a drafted Slack reply ready to send, pull requests waiting for review, and the day's meetings" />
</picture>

Tota is a desktop app for macOS, Linux and Windows. It gathers the reviews, issues, mentions and meetings that are yours, and has a coding agent prepare the work. The agent is [`pi`](https://github.com/earendil-works/pi), which is open source, and it works in its own copy of your project.

- **Start the day with it.** Pull requests on GitHub or GitLab waiting for you get a written review, Slack mentions a drafted reply, and Linear and Jira issues and Sentry errors a plan. On macOS, a review can run the code and add pictures. For each kind you choose [off, prepare or do it](docs/how-it-works.md#your-day). Nothing starts until you turn it on.
- **Hand off a change.** Describe it, answer when it needs you, and read the diff and the checks that ran. Then apply it to your files, open a pull request, ask for changes or discard it.
- **Let it finish.** On [Autopilot](docs/how-it-works.md#autopilot), Tota opens the pull request and fixes failed checks. **Look after it** also takes up review comments and settles conflicts, until the pull request is merged or closed. Tota merges only if you allow that for the project.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/changes-dark.png" />
  <img src="docs/images/changes.png" alt="A finished task in Tota: what changed, which checks ran, and the diff, with buttons to apply it or open a pull request" />
</picture>

## What else it does

- **Plan my day** puts your meetings and everything that waits in order, with a reason for each.
- **Sub-threads:** a task can ask or change something in another project, and goes on when the result is back.
- **Queue:** line up tasks for a project, and they run one after the other.
- **Routines** start tasks on a schedule, or when a pull request, issue, error or Slack message arrives.
- **Pages:** ask for an explanation or an overview, and get a page with diagrams. **Explain** makes one for a pull request.
- **Just ask:** "every morning, fix failed builds" or "add the shop folder as a project". What gives more freedom waits for your OK.
- **From any app:** a shortcut opens a small box for a new task, and the menu bar shows what needs you.
- **In every task:** paste screenshots, see the app in a browser, and use your own terminal. ⌘K finds any task, pull request or setting.

[How it works](docs/how-it-works.md) explains each of them.

> **Beta.** The core workflow is tested on macOS, Linux and Windows. Only macOS has a sandbox. Tota works while the app runs, also with its window closed. Read [what it does and doesn't protect against](docs/safety.md) first.

## Get started

1. **[Download the beta](https://github.com/alaminopu/tota/releases)** for macOS, Windows or Linux. It is not signed with a paid certificate yet, so your system warns you once. The release says how to open it.
2. Install git, [Node.js](https://nodejs.org), the [GitHub CLI](https://cli.github.com) for pull requests, and pi:

   ```bash
   npm install -g @earendil-works/pi-coding-agent   # 1.12 or later
   ```

You can also [install it from source](docs/development.md#install-from-source).

Then open **Settings, Agent** and choose what does the work: the Claude Code you already have installed and signed in, a ChatGPT or GitHub Copilot plan, or an API key for Claude or another provider.

## Docs

- [How it works](docs/how-it-works.md): tasks, projects and their settings, your day, Autopilot
- [Integrations](docs/integrations.md): GitHub, GitLab, Linear, Jira, Sentry, Slack, calendars and any MCP server
- [Safety](docs/safety.md): the sandbox, approvals and their limits
- [Development](docs/development.md): running, testing and finding your way around the code
