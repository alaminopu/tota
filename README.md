# Tota

> **Status: beta.** The core workflow is tested on macOS, Linux and Windows. Only macOS has a sandbox.

Tota is a desktop app for handing coding tasks to an agent and reviewing the result. It runs [`pi`](https://github.com/earendil-works/pi) for you (Tauri v2, Rust, React).

## How it works

1. Open a git repository and describe a change.
2. Tota creates a git worktree on its own branch and runs `pi` there. Your files are not touched.
3. It asks you when it has a plan to approve, a question, a risky command or an edit to a sensitive file.
4. You read the diff and the checks that ran, then **apply** it to your working tree, **open a pull request**, ask for changes, or discard it.

If the changes differ from the ones you reviewed, applying and publishing are refused until you look again. A pull request gets one commit holding exactly what you reviewed, not the agent's own commits. Push hooks run as usual; commit hooks don't. If the task started from your uncommitted edits, the pull request includes them, and Tota shows you the full change first.

You can run tasks in several projects at once; the sidebar lists your projects and what is waiting in each.

**Review** and **Ask** tasks are read-only. **Inbox** starts tasks from Linear issues, pull requests and Slack messages. **Routines** start tasks on a schedule or when something new arrives, while the app is open. They never push or post.

## Requirements

- [`pi`](https://github.com/earendil-works/pi) 1.12 or later, installed with `npm install -g @earendil-works/pi-coding-agent`, and a ChatGPT or GitHub Copilot plan or a model provider API key (set up under Settings, Agent). Anthropic does not allow other apps to sign in with Claude plans, so Claude needs an API key
- git
- [GitHub CLI](https://cli.github.com), signed in, for pull requests

## Integrations

The **Integrations** page connects [MCP](https://modelcontextprotocol.io) servers so tasks can use other services: Sentry, Linear, Slack, GitHub, PostHog, Grafana, Datadog, Notion, Atlassian, Vercel, Supabase, Cloudflare and Stripe, or any server you add by web address or command.

- Most sign in with your browser. Slack and GitHub need a token, because they don't let new apps register themselves.
- Tools the service marks as read-only run freely. Any other tool asks you first, with its exact input. Tota relies on the service's own marking here.
- Review and Ask tasks can only use read-only tools. Tasks started by an outside message ask before every use.
- Tota makes the calls itself, so the agent sees results but not your tokens. A server you add by command runs outside the sandbox with your permissions.

The inbox and routines use separate Slack, Linear and GitHub connections, set up at the bottom of the same page.

## Safety, and its limits

- **Sandbox (macOS):** shell commands, file reads and edits, and git run in a sandbox. They can write only to the task's worktree, temp folders and package caches. They cannot read the keychain, model keys, Tota's tokens or common credential folders. Network access stays open. `pi` itself, and any pi extensions you installed, run outside the sandbox.
- **Linux and Windows:** there is no sandbox. Commands run with your permissions and can read your credentials, so only work with content you trust.
- **Project extensions:** pi settings, extensions and MCP servers inside a project are ignored, because they would run outside the sandbox.
- **Command approval** catches risky commands by pattern. It prevents accidents; it is not a security boundary against a hostile command.
- **Outside text:** tasks started by a Slack, Linear or GitHub routine need approval for every command.
- **Limits:** a daily spending limit (from pi's cost estimates), a step limit and a concurrency limit.
- Tokens are stored in `~/.tota/secrets.json` and `mcp-secrets.json`, unencrypted and readable only by your user account.

## Development

Needs [Bun](https://bun.sh) and [Rust](https://rustup.rs) 1.89 or later.

```bash
bun install
bun run tauri:dev     # the app
bun run dev           # only the UI, in a browser, with sample data (?fresh for first launch)
bun run test          # unit and end-to-end tests; needs pi, uses a scripted local model
bun run tauri:build   # installable bundle
```

Three tests use real services and only run when asked, from `src-tauri`:

```bash
TOTA_LIVE_REPO=/path/to/clone cargo test --test e2e live_github -- --ignored   # opens a draft PR there; close it yourself
cargo test --test e2e live_slack -- --ignored --nocapture                      # reads with the tokens saved in Tota; never posts
cargo test --test e2e live_catalog -- --ignored --nocapture                    # checks each integration still offers sign-in
```

The macOS build is signed ad hoc, not notarized. On another Mac, allow it once under System Settings, Privacy & Security. To distribute it, set `APPLE_SIGNING_IDENTITY` and notarization credentials for a Developer ID ([guide](https://v2.tauri.app/distribute/sign/macos/)).

Set `TOTA_HOME` to keep development data out of `~/.tota`.

| Path | Purpose |
| --- | --- |
| `src-tauri/src/engine.rs` | Owns tasks: pi processes, approvals, limits, apply and publish |
| `src-tauri/src/git.rs` | Worktrees, diffs, commits |
| `src-tauri/resources/tota-extension.ts` | pi extension that enforces approvals and read-only modes |
| `src-tauri/src/routines.rs`, `integrations.rs` | Triggers; Slack, Linear and GitHub |
| `src-tauri/src/mcp.rs`, `src/lib/catalog.ts` | MCP client and sign-in; the services offered |
| `src/lib/useTota.ts` | UI state, mirrored from engine events |

### Demo Slack and Linear data

`docker compose up -d` starts [Backlot](https://github.com/brekkylab/backlot), a local emulator. Start the app with `TOTA_EMULATOR=http://127.0.0.1:8000 bun run tauri:dev` to use it. Release builds ignore this.
