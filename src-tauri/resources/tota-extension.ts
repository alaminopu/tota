/**
 * Tota's guardrails, loaded into every pi worker.
 *
 * Decisions go to the desktop app over pi's extension UI protocol: we call
 * ctx.ui.input() with a "tota:" + JSON title, and the app answers with JSON.
 *
 * The command checks below catch mistakes and make outward actions visible.
 * They are not a security boundary. On macOS the sandbox that every shell
 * command runs in is: it limits writes and hides stored credentials.
 */
import { execFile } from "node:child_process";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { createBashTool } from "@mariozechner/pi-coding-agent";
import { Type } from "typebox";

interface Policy {
	mode: "code" | "review" | "ask";
	root: string;
	sensitive: string[];
	gateSensitive: boolean;
	planFirst: boolean;
	approveCommands: boolean;
	maxSteps: number;
	credentials: string[];
	/** macOS sandbox profile for shell commands, if any. */
	sandbox: string | null;
}

const policy: Policy = JSON.parse(fs.readFileSync(process.env.TOTA_POLICY!, "utf8"));
const root = fs.realpathSync(policy.root);
const home = os.homedir();

/** Command patterns that always belong to the human, through Tota's own buttons. */
const PUBLISHING: [RegExp, string][] = [
	[/\bgit\b[^|;&\n]*\spush\b/, "Tota pushes the branch after the user approves the diff."],
	[/\bgh\s+(pr\s+(create|merge|close|comment|review|edit)|release|repo\s+(delete|edit)|workflow\s+run)\b/, "Tota handles GitHub writes after the user approves."],
];

const RISKY: [RegExp, string][] = [
	[/\bsudo\b/, "Runs with administrator rights"],
	[/\brm\s+(-\w*[rR]\w*|--recursive)/, "Deletes files recursively"],
	[/\bgit\b[^|;&\n]*\s(reset\s+--hard|clean\s+-\w*f|branch\s+-D|config|remote)\b/, "Rewrites git state"],
	[/\b(npm|pnpm|yarn|bun|cargo|gem|twine|poetry)\s+(publish|push)\b/, "Publishes a package"],
	[/\b(curl|wget)\b[^|\n]*\|\s*(ba|z)?sh\b/, "Runs a script from the internet"],
	[/\b(curl|wget)\b.*(\s-X\s*(POST|PUT|PATCH|DELETE)|\s--?d(ata\S*)?\b|\s-F\b|\s-T\b|--upload)/i, "Sends data to another server"],
	[/\bgh\s+api\b/, "Calls the GitHub API"],
	[/\b(docker|podman|kubectl|helm|terraform|pulumi|aws|gcloud|az|fly|vercel|netlify|ssh|scp|rsync)\b/, "Reaches containers, cloud or other machines"],
	[/\b(launchctl|crontab|osascript|systemctl)\b/, "Changes or automates this computer"],
	[/\.ssh\b|\.aws\b|\.gnupg\b|\.netrc\b|auth\.json|secrets\.json|\bsecurity\s+find-/, "Reads stored credentials"],
];

function globToRegex(glob: string): RegExp {
	const g = glob.trim().replace(/^\.\//, "").replace(/\/$/, "");
	const esc = (s: string) => s.replace(/[.+?^${}()|[\]\\]/g, "\\$&").replace(/\*/g, "[^/]*");
	if (!g.includes("/")) return new RegExp(`(^|/)${esc(g)}(/|$)`, "i");
	const body = g
		.split("/")
		.map((s, i, all) => (s === "**" ? (i === all.length - 1 ? ".*" : "(?:.*/)?") : esc(s) + (i < all.length - 1 ? "/" : "")))
		.join("");
	return new RegExp(`^${body}$`, "i");
}
const sensitive = policy.sensitive.filter((s) => s.trim()).map(globToRegex);

/** Resolve symlinks through the closest existing parent, so links can't hide the target. */
function resolveReal(p: string): string {
	let target = p.replace(/^@/, "");
	if (target === "~" || target.startsWith("~/")) target = path.join(home, target.slice(1));
	target = path.resolve(root, target);
	const tail: string[] = [];
	let cur = target;
	for (;;) {
		try {
			return path.join(fs.realpathSync(cur), ...tail);
		} catch {
			const parent = path.dirname(cur);
			if (parent === cur) return target;
			tail.unshift(path.basename(cur));
			cur = parent;
		}
	}
}
const inside = (p: string) => p === root || p.startsWith(root + path.sep);

/** Would reading `p` expose a stored credential? Searches also reach what is below `p`. */
function exposesCredentials(p: string, search: boolean): boolean {
	return policy.credentials.some((c) => {
		const within = p === c || p.startsWith(c + path.sep);
		// Worktrees live inside Tota's own folder, which is otherwise off limits.
		if (within) return !(root.startsWith(c + path.sep) && inside(p));
		return search && c.startsWith(p === path.sep ? p : p + path.sep);
	});
}

/** Commands that only read, so naming a sensitive file in them is fine. */
const READS =
	/^(cat|head|tail|less|ls|grep|rg|wc|diff|cmp|stat|file|sort|uniq|cut|jq|test|\[|cd|pwd|echo|printf|true|git\s+(status|diff|log|show|blame|add|commit|ls-files|grep)|sed\s+-n|(npm|pnpm|yarn|bun|cargo|go)\s+(run\s+)?test|jest|vitest|pytest)(\s|$)/;

/** The sensitive file a shell command may change, judging by the paths it names. */
function sensitiveTarget(command: string): string | undefined {
	const writesFile = />(?!\s*(\/dev\/null|&))/.test(command);
	const steps = command.split(/[;|&\n]+/).map((s) => s.trim()).filter(Boolean);
	if (!writesFile && steps.every((s) => READS.test(s))) return undefined;
	for (const word of command.split(/[\s"'`;|&<>()=,{}]+/)) {
		if (!word || word.startsWith("-")) continue;
		const rel = path.relative(root, resolveReal(word)).split(path.sep).join("/");
		if (rel && !rel.startsWith("..") && sensitive.some((r) => r.test(rel) || r.test(`${rel}/`))) return rel;
	}
	return undefined;
}

const shellQuote = (s: string) => `'${s.replace(/'/g, "'\\''")}'`;
const SECRET_ENV = /(API_KEY|AUTH_TOKEN|OAUTH_TOKEN|ACCESS_TOKEN|GH_TOKEN|GITHUB_TOKEN|SECRET_ACCESS_KEY)$/;

export default function (pi: any) {
	let steps = 0;
	let limit = policy.maxSteps;
	let planApproved = !policy.planFirst;
	const allowed = new Set<string>();

	async function ask(ctx: any, payload: Record<string, unknown>): Promise<any> {
		const raw = await ctx.ui.input("tota:" + JSON.stringify(payload), "");
		if (raw === undefined) return { cancelled: true };
		try {
			return JSON.parse(raw);
		} catch {
			return { cancelled: true };
		}
	}

	async function approve(ctx: any, key: string, payload: Record<string, unknown>) {
		if (allowed.has(key)) return undefined;
		const r = await ask(ctx, payload);
		if (r.approved) {
			if (r.remember) allowed.add(key);
			return undefined;
		}
		return { block: true, reason: r.feedback ? `The user declined: ${r.feedback}` : "The user declined this action. Take another approach or ask them." };
	}

	pi.on("tool_call", async (event: any, ctx: any) => {
		const { toolName, input } = event;
		if (toolName === "ask_user" || toolName === "submit_plan" || toolName === "submit_evidence") return undefined;

		steps++;
		if (steps > limit) {
			const r = await ask(ctx, { kind: "steps", steps: limit });
			if (!r.approved) {
				ctx.abort();
				return { block: true, reason: "The user stopped the run at its step limit." };
			}
			limit = steps + policy.maxSteps;
		}

		const changes = toolName === "bash" || toolName === "write" || toolName === "edit";
		if (changes && policy.mode !== "code") return { block: true, reason: "This is a read-only task." };
		if (changes && !planApproved) {
			return { block: true, reason: "The user wants to approve a plan first. Investigate with read, grep, find, ls and git_read, then call submit_plan." };
		}

		const target = input.path ?? (toolName === "grep" || toolName === "find" ? "." : undefined);
		if (toolName !== "bash" && typeof target === "string") {
			const real = resolveReal(target);
			const rel = path.relative(root, real).split(path.sep).join("/");
			if (changes) {
				if (!inside(real)) return { block: true, reason: `Only files inside ${root} can be changed.` };
				if (policy.gateSensitive && sensitive.some((r) => r.test(rel))) {
					return approve(ctx, `path:${rel}`, { kind: "path", path: rel, tool: toolName, preview: String(input.content ?? JSON.stringify(input.edits ?? input.newText ?? "", null, 2)).slice(0, 4000) });
				}
			} else if (exposesCredentials(real, toolName !== "read" && toolName !== "ls")) {
				return { block: true, reason: "Stored credentials are off limits." };
			} else if (policy.approveCommands && !inside(real)) {
				return { block: true, reason: "This task came from an outside message, so it can only read files in the repository." };
			}
			return undefined;
		}

		if (toolName === "bash") {
			const command = String(input.command ?? "");
			for (const [re, why] of PUBLISHING) if (re.test(command)) return { block: true, reason: why };
			const risk = RISKY.find(([re]) => re.test(command));
			const file = policy.gateSensitive ? sensitiveTarget(command) : undefined;
			if (risk || file || policy.approveCommands) {
				return approve(ctx, `cmd:${command}`, {
					kind: "command",
					command,
					reason: risk ? risk[1] : file ? `May change a sensitive file: ${file}` : "This task came from an outside message, so each command needs your OK",
				});
			}
		}
		return undefined;
	});

	// Runs every shell command in the sandbox, and without keys from the environment.
	const bash = createBashTool(root, {
		spawnHook: ({ command, cwd, env }: any) => ({
			command: policy.sandbox ? `exec /usr/bin/sandbox-exec -f ${shellQuote(policy.sandbox)} /bin/bash -c ${shellQuote(command)}` : command,
			cwd,
			env: Object.fromEntries(Object.entries(env).filter(([k]) => !SECRET_ENV.test(k))),
		}),
	});
	pi.registerTool({ ...bash, execute: (id: string, p: any, signal: any, onUpdate: any) => bash.execute(id, p, signal, onUpdate) });

	const text = (t: string) => ({ content: [{ type: "text", text: t }], details: {} });

	pi.registerTool({
		name: "ask_user",
		label: "Ask the user",
		description: "Ask the user one question when a decision is genuinely theirs and you cannot settle it from the code. Offer concrete options.",
		parameters: Type.Object({
			question: Type.String(),
			options: Type.Optional(Type.Array(Type.String(), { description: "2-4 short answers" })),
		}),
		async execute(_id: string, p: any, _s: any, _u: any, ctx: any) {
			const r = await ask(ctx, { kind: "question", question: p.question, options: p.options ?? [] });
			return text(r.answer ? `The user answered: ${r.answer}` : "The user did not answer. Use your best judgment and state the assumption.");
		},
	});

	pi.registerTool({
		name: "git_read",
		label: "Read git",
		description: "Read git history and changes without modifying anything. 'diff' with no ref shows uncommitted changes.",
		parameters: Type.Object({
			op: Type.Union(["status", "diff", "log", "show", "blame"].map((v) => Type.Literal(v))),
			ref: Type.Optional(Type.String({ description: "Commit, branch or range, e.g. main...HEAD" })),
			path: Type.Optional(Type.String()),
		}),
		async execute(_id: string, p: any) {
			if (p.ref && !/^[\w@^~][\w./@^~{}-]*$/.test(p.ref)) return text("Invalid ref.");
			const args: string[] = {
				status: ["status", "--short", "--branch"],
				diff: ["diff", "--no-ext-diff", "--no-textconv", p.ref ?? "HEAD"],
				log: ["log", "--oneline", "--decorate", "-n", "40", ...(p.ref ? [p.ref] : [])],
				show: ["show", "--no-ext-diff", "--no-textconv", p.ref ?? "HEAD"],
				blame: ["blame", ...(p.ref ? [p.ref] : [])],
			}[p.op as string]!;
			if (p.path) args.push("--", p.path);
			return text(await exec("git", args));
		},
	});

	pi.registerTool({
		name: "pr_read",
		label: "Read pull request",
		description: "Read a GitHub pull request of this repository: its description and comments, its diff, or its checks.",
		parameters: Type.Object({
			number: Type.Integer({ minimum: 1 }),
			part: Type.Union(["description", "diff", "checks"].map((v) => Type.Literal(v))),
		}),
		async execute(_id: string, p: any) {
			const n = String(p.number);
			const args = p.part === "diff" ? ["pr", "diff", n] : p.part === "checks" ? ["pr", "checks", n] : ["pr", "view", n, "--comments"];
			return text(await exec("gh", args));
		},
	});

	if (policy.mode === "code") {
		pi.registerTool({
			name: "submit_plan",
			label: "Submit plan",
			description: "Send a short implementation plan to the user for approval before changing anything.",
			parameters: Type.Object({ plan: Type.String({ description: "Markdown: steps, files you will touch, how you will verify, risks" }) }),
			async execute(_id: string, p: any, _s: any, _u: any, ctx: any) {
				if (planApproved) return text("No approval needed. Go ahead.");
				const r = await ask(ctx, { kind: "plan", plan: p.plan });
				if (r.approved) {
					planApproved = true;
					return text("Plan approved." + (r.feedback ? ` Note from the user: ${r.feedback}` : "") + " Go ahead and implement it.");
				}
				return text(`Plan not approved. ${r.feedback ? `Feedback: ${r.feedback}` : ""} Revise it and call submit_plan again.`);
			},
		});

		pi.registerTool({
			name: "submit_evidence",
			label: "Submit evidence",
			description: "Call once after finishing and verifying a code change, to help the user review it. Be honest about gaps.",
			parameters: Type.Object({
				summary: Type.String({ description: "What changed and why, 1-3 sentences" }),
				verification: Type.String({ description: "What you ran and what it showed" }),
				assumptions: Type.Optional(Type.Array(Type.String())),
				untested: Type.Optional(Type.Array(Type.String())),
				prTitle: Type.String({ description: "Imperative pull request title, under 70 characters" }),
			}),
			async execute() {
				return text("Recorded.");
			},
		});
	}
}

function exec(bin: string, args: string[]): Promise<string> {
	return new Promise((resolve) => {
		execFile(bin, args, { cwd: root, maxBuffer: 16 * 1024 * 1024, timeout: 60_000 }, (err, stdout, stderr) => {
			const out = err && !stdout ? `Error: ${stderr || err.message}` : stdout || "(no output)";
			resolve(out.length > 80_000 ? out.slice(0, 80_000) + "\n… (truncated; narrow it with path)" : out);
		});
	});
}
