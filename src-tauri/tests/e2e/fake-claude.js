#!/usr/bin/env node
// Stands in for Claude Code: the same options, messages and use of MCP servers, with the scripted model behind it.
const { spawn } = require("node:child_process");
const fs = require("node:fs");
const path = require("node:path");
const { createInterface } = require("node:readline");

const args = process.argv.slice(2);
const opt = (name) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);
const out = (v) => process.stdout.write(`${JSON.stringify(v)}\n`);

if (args[0] === "auth") {
	out({ loggedIn: true, authMethod: "claude.ai", subscriptionType: "max", email: "nobody@example.com" });
} else if (opt("--output-format") === "json") {
	out({ type: "result", is_error: false, result: "OK" });
} else {
	run();
}

async function run() {
	const store = path.join(process.env.PI_CODING_AGENT_DIR, "..", "claude");
	fs.mkdirSync(store, { recursive: true });
	const model = opt("--model") ?? "default";
	const session = opt("--resume") ?? opt("--session-id");
	const file = path.join(store, `${session}.json`);
	const messages = opt("--resume") ? JSON.parse(fs.readFileSync(file, "utf8")) : [];
	const leaked = Object.keys(process.env).filter((k) => k.startsWith("ANTHROPIC_"));
	fs.writeFileSync(path.join(store, `${session}.args.json`), JSON.stringify({ args, leaked, cwd: process.cwd(), prompt: fs.readFileSync(opt("--append-system-prompt-file"), "utf8") }));

	const { tota } = JSON.parse(fs.readFileSync(opt("--mcp-config"), "utf8")).mcpServers;
	const server = spawn(tota.command, tota.args, { stdio: ["pipe", "pipe", "inherit"] });
	const calls = new Map();
	createInterface({ input: server.stdout }).on("line", (l) => {
		const m = JSON.parse(l);
		calls.get(m.id)(m.result);
	});
	let n = 0;
	const ask = (method, params) =>
		new Promise((ok) => {
			calls.set(++n, ok);
			server.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: n, method, params })}\n`);
		});
	await ask("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "fake", version: "1" } });
	const { tools } = await ask("tools/list", {});
	const own = model === "own-tools" ? ["Bash"] : [];
	out({ type: "system", subtype: "init", session_id: session, model, tools: [...own, ...tools.map((t) => `mcp__tota__${t.name}`)] });

	let stop = () => {};
	let stopped = false;
	let busy = Promise.resolve();
	const turn = async (text) => {
		stopped = false;
		const end = new Promise((ok) => (stop = () => ((stopped = true), ok("stopped"))));
		const result = (v) => out({ type: "result", subtype: "success", is_error: false, session_id: session, total_cost_usd: 0.5, ...v });
		if (model === "signed-out") return result({ is_error: true, result: "Not logged in · Please run /login", total_cost_usd: 0 });
		messages.push({ role: "user", content: text });
		while (!stopped) {
			const step = await (await fetch(`${process.env.TOTA_EMULATOR}/claude/step`, { method: "POST", body: JSON.stringify({ messages }) })).json();
			const event = (e) => out({ type: "stream_event", parent_tool_use_id: null, event: e });
			event({ type: "message_start" });
			if (!step.tool) {
				event({ type: "content_block_start", content_block: { type: "text", text: "" } });
				event({ type: "content_block_delta", delta: { type: "text_delta", text: step.text } });
				event({ type: "message_stop" });
				messages.push({ role: "assistant", content: step.text });
				fs.writeFileSync(file, JSON.stringify(messages));
				return result({ result: step.text });
			}
			event({ type: "message_stop" });
			messages.push({ role: "assistant", content: "" });
			const call = ask("tools/call", { name: step.tool, arguments: step.args, _meta: { "claudecode/toolUseId": `toolu_${session.slice(0, 8)}_${messages.length}` } });
			const answer = await Promise.race([call, end]);
			messages.push({ role: "tool", content: answer === "stopped" ? "stopped" : answer.content });
		}
		fs.writeFileSync(file, JSON.stringify(messages));
		result({ subtype: "error_during_execution", is_error: true });
	};
	createInterface({ input: process.stdin })
		.on("line", (l) => {
			const m = JSON.parse(l);
			if (m.type === "user") busy = busy.then(() => turn(m.message.content));
			else if (m.request?.subtype === "interrupt") stop();
		})
		.on("close", () => {
			server.stdin.end();
			process.exit(0);
		});
}
