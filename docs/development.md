# Development

Needs [Bun](https://bun.sh) and [Rust](https://rustup.rs) 1.89 or later.

```bash
bun install
bun run tauri:dev     # the app
bun run dev           # only the UI, in a browser, with sample data
bun run test          # unit and end-to-end tests; needs pi, uses a scripted local model
bun run tauri:build   # installable bundle
```

## Install from source

On a Mac, with [just](https://just.systems) (`brew install just`):

```bash
just install        # the latest main from GitHub; your branch and files are left alone
just install here   # this folder as it is, with changes you have not committed
```

This closes Tota and any development version, replaces the app in Applications and removes the leftover build, so only one Tota shows up. Settings and tasks stay. It stops if tasks are running or waiting for you; `--force` goes ahead anyway. Without just, run `scripts/install.sh`.

## The build folder

Build files are in `src-tauri/target`, and add up over time. `just tidy` removes those of development builds. The next build then starts from nothing, which takes a minute or two.

## Tests inside a Tota task

When Tota works on its own source, its agent can run `bun run test`, end-to-end tests included. macOS allows no sandbox inside another, so there they go the way they do on Linux, without it. The few that are about the sandbox itself, a terminal or a browser are skipped; run those in a normal terminal, or leave them to CI.

## Tests against real services

Three tests use real services and only run when asked, from `src-tauri`:

```bash
TOTA_LIVE_REPO=/path/to/clone cargo test --test e2e live_github -- --ignored   # opens a draft PR there; close it yourself
cargo test --test e2e live_slack -- --ignored --nocapture                      # reads with the tokens saved in Tota; never posts
cargo test --test e2e live_catalog -- --ignored --nocapture                    # checks each integration still offers sign-in
```

## Releasing

1. Set the version in `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `Cargo.lock`, and write `docs/release-notes.md`.
2. Once that is merged, tag it: `git tag v0.3.0-beta.1 && git push origin v0.3.0-beta.1`.
3. The Release workflow builds the installers, starts each one and makes a draft. Look it over, then publish it on GitHub.

## Signing

The macOS build is signed ad hoc, not notarized. On another Mac, allow it once under System Settings, Privacy & Security. To distribute it, set `APPLE_SIGNING_IDENTITY` and notarization credentials for a Developer ID ([guide](https://v2.tauri.app/distribute/sign/macos/)).

Set `TOTA_HOME` to keep development data out of `~/.tota`.

## Where things are

| Path | Purpose |
| --- | --- |
| `src-tauri/src/engine.rs` | Owns tasks: agent processes, approvals, limits, apply and publish |
| `src-tauri/src/git.rs` | Worktrees, diffs, commits |
| `src-tauri/resources/tota-extension.ts` | pi extension that enforces approvals and read-only modes |
| `src-tauri/resources/claude-bridge.mjs`, `src-tauri/src/claude_code.rs` | Runs a task with Claude Code instead: speaks pi's protocol to the engine, and lends Claude Code the extension's tools over MCP |
| `src-tauri/src/workflow.rs`, `shared.rs` | The user's workflows; those a project brings, and the user's yes to them |
| `src-tauri/src/line.rs` | The queue of each project |
| `src-tauri/src/research.rs` | Research: the parts it ends with, and the tasks made from them |
| `src-tauri/src/routines.rs`, `integrations.rs`, `jira.rs`, `gitlab.rs`, `sentry.rs` | Triggers; Slack, Linear, GitHub, Jira, GitLab and Sentry |
| `src-tauri/src/desk.rs` | The user's work from every service and project, and the tasks started for it |
| `src-tauri/src/again.rs` | What a review of a pull request has to go through from before: earlier findings and open comments |
| `src-tauri/src/mcp.rs`, `src/lib/catalog.ts` | MCP client and sign-in; the services offered |
| `src/lib/useTota.ts` | UI state, mirrored from engine events |
| `src/dev/` | Sample data, and the scripted agent behind the browser preview and the website's demo |
| `site/` | The website |

## The browser preview

`bun run dev` opens the UI with sample data. Add these to the address to see other states: `?fresh` (first launch), `?inbox=all` or `?inbox=none`, `?oldpi`, `?cc` (Claude Code in use), `?claude=none` or `?claude=out` (not installed, not signed in), `?nested` (a project inside another, and a missing one), `?again` (a second review of a pull request, and the first one), `?research` (a design with its parts) and `?research=started` (what became of them), `?shared` (workflows a project shares: new, changed and in use), `?shared=used` or `?shared=broken`, `?tour` (the website's walkthrough).

The Mac app draws with WebKit, so check UI changes in Safari as well as Chrome.

The queue, pause and restart have a model in `src-tauri/tests/e2e/model.rs`. [Stateright](https://github.com/stateright/stateright) goes through every order in which things can happen to three tasks, and says which steps lead to a broken rule. The model decides with the real code of `line.rs`. A second test takes the real engine through the same steps and compares the two, so the model can't drift from it. `TOTA_SEED=40 cargo test --test e2e the_engine_does` tries other steps. When you add something that starts, stops or holds a task, add it to `Act`.

`talk.rs` does the same for tasks that ask each other something, with the real code of `threads.rs`: whoever asks hears the answer, whatever the order.

Rules about access and about text from others are tried on generated input with [proptest](https://github.com/proptest-rs/proptest), next to the other unit tests.

`TOTA_LIVE_CLAUDE=haiku cargo test --test e2e live_claude -- --ignored --nocapture` runs one small task with the Claude Code you are signed in to. It uses a little of your plan.

`TOTA_LIVE_PR=https://github.com/owner/repo/pull/1 cargo test --test e2e live_pr -- --ignored --nocapture` reads a real pull request with your `gh` sign-in.

## The website

`site/` is the page at <https://alaminopu.github.io/tota/>. Its demo is the app's real interface with sample data, so it stays current by itself.

```bash
bun run site          # live, at http://localhost:5190
bun run site:build    # into dist-site
```

Pushing to `main` publishes it (`.github/workflows/site.yml`).

## Demo Slack and Linear data

`docker compose up -d` starts [Backlot](https://github.com/brekkylab/backlot), a local emulator. Start the app with `TOTA_EMULATOR=http://127.0.0.1:8000 bun run tauri:dev` to use it. Release builds ignore this.
