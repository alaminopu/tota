<p align="center"><img src="src-tauri/icons/128x128.png" width="88" alt="" /></p>
<h1 align="center">Tota</h1>
<p align="center">Hand off coding tasks. Keep the final say.</p>
<p align="center"><a href="https://alaminopu.github.io/tota/"><b>Try the live demo</b></a> · <a href="docs">Docs</a></p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/changes-dark.png" />
  <img src="docs/images/changes.png" alt="A finished task in Tota: what changed, which checks ran, and the diff, with buttons to apply it or open a pull request" />
</picture>

Tota is a desktop app for macOS, Linux and Windows. It runs [`pi`](https://github.com/earendil-works/pi), an open source coding agent, in its own copy of your project, and shows you the result before it reaches your files.

1. **Describe** a change, or start from a Linear issue, pull request or Slack message.
2. **Answer** when it needs you: a plan to approve, a question, a risky command.
3. **Read the diff** and the checks that ran.
4. **Apply it** to your files, open a pull request, ask for changes, or discard it.

> **Beta.** The core workflow is tested on all three systems. Only macOS has a sandbox. Read [what it does and doesn't protect against](docs/safety.md) first.

Or start the day with it. **Today** gathers the reviews, mentions, issues and meetings that are yours, and Tota can [have the first draft ready](docs/how-it-works.md#your-day): reviews written, replies drafted, plans waiting for your yes.

## Get started

You need [Bun](https://bun.sh), [Rust](https://rustup.rs) 1.89 or later, git, and the [GitHub CLI](https://cli.github.com) for pull requests. There is no download yet, so build it:

```bash
npm install -g @earendil-works/pi-coding-agent   # 1.12 or later
git clone https://github.com/alaminopu/tota && cd tota
bun install
bun run tauri:build
```

Then open **Settings, Agent** and sign in with a ChatGPT or GitHub Copilot plan, or add an API key for a model provider.

## Docs

- [How it works](docs/how-it-works.md): tasks, reviews, the inbox and routines
- [Integrations](docs/integrations.md): Sentry, Linear, Slack, Grafana and any MCP server
- [Safety](docs/safety.md): the sandbox, approvals and their limits
- [Development](docs/development.md): running, testing and finding your way around the code
