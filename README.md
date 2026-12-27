# Tota

> **Status: Alpha — In Development**
> Tota is an early-stage prototype under active development. Expect breaking changes, rough edges, and placeholder integrations while the core runtime is being built.

Tota is a calm, cross-platform autonomous engineering desktop app (**Tauri v2 + Rust + React + TypeScript**) backed by [`pi`](https://github.com/badlogic/pi-mono) (`pi --mode rpc`).

## Current Capabilities (Alpha)

- **Native cross-platform shell** — lightweight Tauri v2 desktop app (macOS, Windows, Linux) with a warm, calm workspace UI.
- **Live `pi` RPC harness** — spawns isolated `pi --mode rpc` subprocesses from Rust, streams JSONL text/tool events to the UI, supports follow-up steering, and stops active workers on **Pause**.
- **Human-in-the-loop workflows (UI prototype)** — expandable **Today** sheets for PR approvals (with Evidence Pack, code diff, reversible/irreversible side-effect ledger, and SHA-bound stale approval protection), **Plan Gates**, **Clarifications**, **Code & Review** chat, **Routines**, **Agents & Memory**, **Outcomes**, and **Trust & Tools**.

## Prerequisites

- [Bun](https://bun.sh/) (or Node.js 20+)
- [Rust](https://rustup.rs/) (`rustc >= 1.89`)
- [`pi`](https://github.com/badlogic/pi-mono) installed in `PATH` (optional for UI preview, required for live runs)

## Development

```bash
bun install
bun run tauri:dev
```

## Local Emulator Stack (Slack, Linear, GitHub)

Tota ships with a Docker Compose dev stack powered by [`brekkylab/backlot`](https://github.com/brekkylab/backlot) so you can develop and test Slack, Linear, and GitHub workflows locally without live workspace tokens or rate limits:

```bash
docker compose up -d
```

Default emulated endpoints:
- **Backlot root:** `http://127.0.0.1:8000`
- **Slack Web API:** `http://127.0.0.1:8000/slack/api`
- **Linear GraphQL:** `http://127.0.0.1:8000/linear/graphql`
- **GitHub API:** `http://127.0.0.1:8000/github`

## Production Bundle

```bash
bun run tauri:build
```
