// Uses the installed pi's own modules for the two things its command line
// can't do for us: say which model it recommends, and sign in without a terminal.
//   node -e <this file> <pi's dist folder> info
//   node -e <this file> <pi's dist folder> login <provider>
import path from "node:path";
import { pathToFileURL } from "node:url";

const [dist, action, provider] = process.argv.slice(1);
const load = (file) => import(pathToFileURL(path.join(dist, file)).href);
const send = (v) => process.stdout.write(JSON.stringify(v) + "\n");

const { ModelRuntime } = await load("index.js");
const pi = await ModelRuntime.create();

if (action === "info") {
	const { defaultModelPerProvider = {} } = await load("core/model-resolver.js").catch(() => ({}));
	const models = {};
	// The ones that can't be shown a picture.
	const blind = [];
	for (const m of await pi.getAvailable()) {
		(models[m.provider] ??= []).push(m.id);
		if (m.input && !m.input.includes("image")) blind.push(`${m.provider}/${m.id}`);
	}
	const recommended = {};
	for (const [p, ids] of Object.entries(models)) recommended[p] = ids.includes(defaultModelPerProvider[p]) ? defaultModelPerProvider[p] : ids[0];
	const kinds = Object.fromEntries((await pi.listCredentials()).map((c) => [c.providerId, c.type]));
	send({ recommended, kinds, blind });
} else if (action === "login") {
	await pi.login(provider, "oauth", {
		prompt: async (p) => {
			// The first way to sign in is the browser.
			if (p.type === "select") return p.default ?? p.options[0].id;
			// The one question asked is for a GitHub Enterprise address. Empty means github.com.
			if (p.type === "text") return "";
			// Pasting a code by hand: the browser finishes first, and cancels this.
			return new Promise((_, reject) => p.signal?.addEventListener("abort", () => reject(new Error("Cancelled")), { once: true }));
		},
		notify: (e) => {
			if (e.type === "auth_url") send({ url: e.url, instructions: "" });
			if (e.type === "device_code") send({ url: e.verificationUri, instructions: `Enter code: ${e.userCode}` });
		},
	});
	send({ done: true });
}
await pi.dispose();
process.exit(0);
