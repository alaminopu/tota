/**
 * Runs a task with the user's own Claude Code, unmodified and signed in by them.
 *
 * To the app this looks like `pi --mode rpc`: the same messages in, the same events
 * out. Claude Code gets none of its own tools, settings, hooks or servers. It gets
 * Tota's tools over MCP, which pass the same checks (tota-extension.ts) and run in
 * the same sandbox as with pi. Nothing here reads, keeps or passes on its sign-in.
 *
 *   node claude-bridge.mjs <job.json>       the bridge
 *   node claude-bridge.mjs --relay <file>   started by Claude Code: its MCP server, a pipe to the bridge
 */
import { spawn } from "node:child_process";
import { randomUUID, timingSafeEqual } from "node:crypto";
import * as fs from "node:fs";
import * as net from "node:net";
import * as path from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath, pathToFileURL } from "node:url";

if (process.argv[2] === "--relay") {
	const { port, key } = JSON.parse(fs.readFileSync(process.argv[3], "utf8"));
	const s = net.connect(port, "127.0.0.1", () => {
		s.write(`${key}\n`);
		process.stdin.pipe(s);
		s.pipe(process.stdout);
	});
	s.on("error", () => process.exit(1));
	s.on("close", () => process.exit(0));
} else {
	const job = JSON.parse(fs.readFileSync(process.argv[2], "utf8"));
	bridge(job).catch((e) => {
		console.error(e?.message ?? String(e));
		process.exit(1);
	});
}

/**
 * @param job {{ dist, extension, root, tools: string[], prompt, context: boolean, sessions, session?, model, effort, claude, folder, plan: boolean, budget: number }}
 * `folder` is this task's own, in a place its shell can't read. With a plan nothing is billed, so nothing is counted.
 */
async function bridge(job) {
	const out = (v) => process.stdout.write(`${JSON.stringify(v)}\n`);
	const pi = await import(pathToFileURL(path.join(job.dist, "index.js")).href);
	const { validateToolArguments } = await validation(job.dist);

	// ---- the tools, with the checks in front of them ---------------------------------

	// From an empty folder, so that nothing in the project is loaded along with it.
	const empty = path.join(job.folder, "empty");
	fs.mkdirSync(empty, { recursive: true });
	const loaded = await pi.discoverAndLoadExtensions([job.extension], empty, empty);
	if (loaded.errors.length || loaded.extensions.length !== 1) {
		out({ type: "extension_error", extensionPath: job.extension, error: loaded.errors[0]?.error ?? "it was not found" });
		return;
	}
	const [guard] = loaded.extensions;
	const checks = guard.handlers.get("tool_call") ?? [];
	if (!checks.length) {
		out({ type: "extension_error", extensionPath: job.extension, error: "it checks nothing" });
		return;
	}
	const tools = new Map([pi.createGrepTool, pi.createFindTool, pi.createLsTool].map((make) => make(job.root)).map((t) => [t.name, t]));
	for (const [name, { definition }] of guard.tools) tools.set(name, definition);
	for (const name of tools.keys()) if (!job.tools.includes(name)) tools.delete(name);

	const questions = new Map();
	const input = (title) =>
		new Promise((answer) => {
			const id = randomUUID();
			questions.set(id, answer);
			out({ type: "extension_ui_request", id, method: "input", title });
		});
	const turn = new AbortController();
	const ctx = { cwd: job.root, hasUI: true, ui: { input }, abort: () => stop() };

	/** One check at a time, as the counting and the approvals expect. */
	let gate = Promise.resolve();
	const checked = (event) => {
		const mine = gate.then(async () => {
			for (const check of checks) {
				const no = await check(event, ctx);
				if (no?.block) throw new Error(no.reason || "Not allowed.");
			}
		});
		gate = mine.catch(() => {});
		return mine;
	};

	async function use(name, args, id) {
		const tool = tools.get(name);
		const mine = turn.signal;
		out({ type: "tool_execution_start", toolCallId: id, toolName: name, args });
		let result;
		let isError = false;
		try {
			if (!tool) throw new Error(`There is no tool called ${name}.`);
			const params = validateToolArguments(tool, { type: "toolCall", id, name, arguments: args });
			await checked({ type: "tool_call", toolCallId: id, toolName: name, input: params });
			if (mine.aborted) throw new Error("Stopped.");
			result = await tool.execute(id, params, mine, undefined, ctx);
			isError = result.isError === true;
		} catch (e) {
			isError = true;
			result = { content: [{ type: "text", text: e?.message ?? String(e) }] };
		}
		out({ type: "tool_execution_end", toolCallId: id, toolName: name, result: { content: result.content }, isError });
		return { content: result.content, isError };
	}

	// ---- the server Claude Code finds them on ------------------------------------------

	const key = randomUUID();
	const server = net.createServer((s) => {
		let known = false;
		const say = (v) => s.writable && s.write(`${JSON.stringify({ jsonrpc: "2.0", ...v })}\n`);
		s.on("error", () => {});
		createInterface({ input: s }).on("line", async (line) => {
			if (!known) {
				const given = Buffer.from(line);
				known = given.length === key.length && timingSafeEqual(given, Buffer.from(key));
				if (!known) s.destroy();
				return;
			}
			let m;
			try {
				m = JSON.parse(line);
			} catch {
				return;
			}
			if (m.id === undefined) return;
			if (m.method === "initialize") {
				say({ id: m.id, result: { protocolVersion: m.params?.protocolVersion ?? "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "tota", version: "1" } } });
			} else if (m.method === "ping") {
				say({ id: m.id, result: {} });
			} else if (m.method === "tools/list") {
				const list = [...tools.values()].map((t) => ({
					name: t.name,
					description: t.description,
					inputSchema: JSON.parse(JSON.stringify(t.parameters)),
					// Otherwise long results go to a file, which it has no tool to read.
					_meta: { "anthropic/maxResultSizeChars": 300_000, "anthropic/alwaysLoad": true },
				}));
				say({ id: m.id, result: { tools: list } });
			} else if (m.method === "tools/call") {
				const id = m.params._meta?.["claudecode/toolUseId"];
				say({ id: m.id, result: await use(m.params.name, m.params.arguments ?? {}, typeof id === "string" ? id : `call-${randomUUID()}`) });
			} else {
				say({ id: m.id, error: { code: -32601, message: "Not supported" } });
			}
		});
	});
	await new Promise((ok, no) => server.on("error", no).listen(0, "127.0.0.1", ok));

	// ---- Claude Code ---------------------------------------------------------------------

	const before = job.session && readSession(job.session);
	const session = before?.session ?? randomUUID();
	const sessionFile = before ? job.session : path.join(job.sessions, `${session}.claude.json`);
	const write = (name, text) => {
		const file = path.join(job.folder, name);
		fs.writeFileSync(file, text, { mode: 0o600 });
		return file;
	};
	const door = write("relay.json", JSON.stringify({ port: server.address().port, key }));
	const relay = { type: "stdio", command: process.execPath, args: [fileURLToPath(import.meta.url), "--relay", door], alwaysLoad: true };
	const mcp = write("mcp.json", JSON.stringify({ mcpServers: { tota: relay } }));
	const where = `The project is in ${job.root}. Your tools already work there, and paths are relative to it. The folder you were started in is empty and has nothing to do with it.`;
	const prompt = write("prompt.md", [where, job.prompt, job.context && projectWords(job.root)].filter(Boolean).join("\n\n"));

	const env = { ...process.env };
	delete env.TOTA_POLICY;
	Object.assign(env, {
		ENABLE_TOOL_SEARCH: "false",
		// A question can wait for the user as long as it takes.
		MCP_TOOL_TIMEOUT: "100000000",
		CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT: "0",
		MAX_MCP_OUTPUT_TOKENS: "100000",
		DISABLE_AUTOUPDATER: "1",
		CLAUDE_CODE_DISABLE_AUTO_MEMORY: "1",
	});
	const args = [
		"-p", "--verbose", "--input-format", "stream-json", "--output-format", "stream-json", "--include-partial-messages",
		"--tools", "", "--strict-mcp-config", "--mcp-config", mcp, "--allowedTools", "mcp__tota__*", "--permission-prompts", "none",
		"--restricted", "--disable-slash-commands", "--no-chrome", "--settings", JSON.stringify({ disableAllHooks: true, enableArtifact: false }),
		"--append-system-prompt-file", prompt,
		...(before ? ["--resume", session] : ["--session-id", session]),
		...(job.model ? ["--model", job.model] : []),
		...(job.effort ? ["--effort", job.effort] : []),
		...(job.budget && !job.plan ? ["--max-budget-usd", String(job.budget)] : []),
	];
	// npm installs a script on some systems, which only node can start.
	const script = /\.[cm]?js$/.test(job.claude);
	const child = spawn(script ? process.execPath : job.claude, script ? [job.claude, ...args] : args, { cwd: empty, env, stdio: ["pipe", "pipe", "pipe"], windowsHide: true });
	const tell = (v) => child.stdin.writable && child.stdin.write(`${JSON.stringify(v)}\n`);
	child.stdin.on("error", () => {});
	let complaints = "";
	child.stderr.on("data", (d) => (complaints = (complaints + d).slice(-4000)));

	let running = false;
	let started = false;
	let stopping = false;
	let model = "";
	// A session that goes on also goes on counting.
	let spent = before?.spent ?? 0;
	let refused = 0;
	let said = "";
	let wait = [];
	const begin = () => {
		if (running) return;
		running = true;
		out({ type: "agent_start" });
	};
	const keep = () => fs.writeFileSync(sessionFile, JSON.stringify({ session, spent }), { mode: 0o600 });
	const state = () => {
		// Only once there is a conversation to go back to.
		if (!started) return;
		for (const id of wait.splice(0)) out({ type: "response", id, command: "get_state", success: true, data: { sessionFile, model: { provider: "claude-code", id: model } } });
	};
	function stop() {
		if (stopping) return;
		stopping = true;
		turn.abort();
		tell({ type: "control_request", request_id: randomUUID(), request: { subtype: "interrupt" } });
	}

	const fail = (errorMessage) => {
		out({ type: "message_end", message: { role: "assistant", stopReason: "error", provider: "Claude Code", model: model || job.model || "default", errorMessage } });
		running = false;
		out({ type: "agent_end" });
	};
	const unguarded = (error) => {
		out({ type: "extension_error", extensionPath: job.extension, error });
		child.kill();
	};

	const heard = {
		system(m) {
			if (m.subtype === "init") {
				// Whatever it has beyond Tota's tools would run without the checks.
				const foreign = (m.tools ?? []).filter((t) => !t.startsWith("mcp__tota__"));
				if (foreign.length) return unguarded(`this version of Claude Code brought its own tools (${foreign.slice(0, 5).join(", ")})`);
				if (!m.tools?.length) return unguarded("Claude Code could not reach Tota's tools");
				model = m.model || job.model || "default";
				begin();
			} else if (m.subtype === "api_retry") {
				// It would go on for minutes, but a sign-in does not come back by itself.
				if (m.error === "authentication_failed" && ++refused >= 3) {
					fail(SIGN_IN);
					child.kill();
					return;
				}
				out({ type: "auto_retry_start", errorMessage: RETRIES[m.error] ?? String(m.error ?? "temporary error") });
			}
		},
		stream_event(m) {
			if (m.parent_tool_use_id) return;
			if (!started) {
				started = true;
				fs.mkdirSync(job.sessions, { recursive: true });
				keep();
				state();
			}
			const e = m.event;
			if (e.type === "content_block_start" && e.content_block?.type === "text" && said) return text("\n\n");
			if (e.type === "content_block_delta" && e.delta?.type === "text_delta") return text(e.delta.text);
			if (e.type === "message_stop" && said) {
				said = "";
				out({ type: "message_end", message: { role: "assistant", stopReason: "stop" } });
			}
		},
		result(m) {
			const total = m.total_cost_usd ?? 0;
			const cost = job.plan ? 0 : Math.max(0, total - spent);
			spent = Math.max(spent, total);
			if (started) keep();
			said = "";
			if (!stopping && (m.is_error || (m.subtype && m.subtype !== "success"))) {
				const raw = [m.result, ...(m.errors ?? [])].filter(Boolean).join("\n") || m.subtype;
				if (before && /no conversation found/i.test(raw)) {
					// Without the file, the next message comes with everything that was said before.
					fs.rmSync(sessionFile, { force: true });
					return fail("Claude Code no longer has this conversation. Send a message to go on from what was said here.");
				}
				if (cost) out({ type: "message_end", message: { role: "assistant", stopReason: "stop", usage: { cost: { total: cost } } } });
				return fail(why(m.subtype, raw));
			}
			out({ type: "message_end", message: { role: "assistant", stopReason: "stop", usage: { cost: { total: cost } } } });
			running = false;
			out({ type: "agent_end" });
		},
	};
	function text(delta) {
		begin();
		said += delta;
		out({ type: "message_update", assistantMessageEvent: { type: "text_delta", delta } });
	}

	createInterface({ input: child.stdout }).on("line", (line) => {
		let m;
		try {
			m = JSON.parse(line);
		} catch {
			return;
		}
		heard[m.type]?.(m);
	});
	const ended = (code) => {
		if (/unknown option/i.test(complaints)) complaints = "This version of Claude Code is too old for Tota. Run `claude update` in a terminal.";
		if (!stopping && complaints.trim()) console.error(complaints.trim());
		// Leaving also ends the servers and the browser that the tools started.
		process.exit(code === 0 || stopping ? 0 : 1);
	};
	child.on("error", (e) => {
		complaints = e.code === "ENOENT" ? "Claude Code was not found. Install it, or choose another agent in Settings → Agent." : `Claude Code could not be started: ${e.message}`;
		ended(1);
	});
	child.on("close", ended);

	// ---- the app -------------------------------------------------------------------------

	const orders = createInterface({ input: process.stdin });
	orders.on("line", (line) => {
		let m;
		try {
			m = JSON.parse(line);
		} catch {
			return;
		}
		if (m.type === "prompt") {
			// Sent during a turn, it is read as soon as the current step is done.
			begin();
			const pictures = (m.images ?? []).map((i) => ({ type: "image", source: { type: "base64", media_type: i.mimeType, data: i.data } }));
			const content = pictures.length ? [...pictures, { type: "text", text: m.message }] : m.message;
			tell({ type: "user", message: { role: "user", content }, parent_tool_use_id: null });
		} else if (m.type === "get_state") {
			wait.push(m.id);
			state();
		} else if (m.type === "abort") {
			stop();
		} else if (m.type === "extension_ui_response") {
			questions.get(m.id)?.(m.cancelled ? undefined : m.value);
			questions.delete(m.id);
		}
	});
	orders.on("close", () => {
		stopping = true;
		turn.abort();
		child.kill();
		// It normally goes at once, and takes us along.
		setTimeout(() => process.exit(0), 1000).unref();
	});
}

const RETRIES = { rate_limit: "Claude's rate limit was reached", overloaded: "Claude is overloaded", server_error: "Claude had a server error" };

const SIGN_IN = "Claude Code is not signed in. Run `claude` in a terminal and sign in there, then send a message to continue.";

function why(kind, raw) {
	if (kind === "error_max_budget_usd") return "Stopped at today's spending limit. Raise it in Settings → Limits, then send a message to continue.";
	return /\/login|not logged in|failed to authenticate/i.test(raw) ? SIGN_IN : raw;
}

function readSession(file) {
	try {
		const { session, spent } = JSON.parse(fs.readFileSync(file, "utf8"));
		return /^[\w-]{36}$/.test(session) ? { session, spent: Number(spent) || 0 } : undefined;
	} catch {
		return undefined;
	}
}

/** The project's own instructions for agents. Only a real file inside it, since a link could lead anywhere. */
function projectWords(root) {
	for (const name of ["AGENTS.md", "CLAUDE.md"]) {
		try {
			const file = fs.realpathSync(path.join(root, name));
			if (!file.startsWith(fs.realpathSync(root) + path.sep)) continue;
			return `# The project's instructions (${name})\n\n${fs.readFileSync(file, "utf8").slice(0, 60_000)}`;
		} catch {}
	}
	return "";
}

/** pi checks and tidies what a model passes to a tool. It does so in a package of its own. */
async function validation(dist) {
	const places = [path.join(dist, "..", "node_modules"), path.join(dist, "..", "..", "..")];
	for (const p of places) {
		const file = path.join(p, "@earendil-works", "pi-ai", "dist", "utils", "validation.js");
		if (fs.existsSync(file)) return import(pathToFileURL(file).href);
	}
	throw new Error("This version of pi is not supported here. Update it from Settings → Agent.");
}
