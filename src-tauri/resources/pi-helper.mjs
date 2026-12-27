// Uses the installed pi's own modules for the two things its command line
// can't do for us: say which model it recommends, and sign in to a plan.
//   node -e <this file> <pi's dist folder> info
//   node -e <this file> <pi's dist folder> login <provider>
import path from "node:path";
import { pathToFileURL } from "node:url";

const [dist, action, provider] = process.argv.slice(1);
const load = (file) => import(pathToFileURL(path.join(dist, file)).href);
const send = (v) => process.stdout.write(JSON.stringify(v) + "\n");

const { AuthStorage, ModelRegistry } = await load("index.js");
const auth = AuthStorage.create();

if (action === "info") {
	const { defaultModelPerProvider = {} } = await load("core/model-resolver.js").catch(() => ({}));
	const models = {};
	for (const m of ModelRegistry.create(auth).getAvailable()) (models[m.provider] ??= []).push(m.id);
	const recommended = {};
	for (const [p, ids] of Object.entries(models)) recommended[p] = ids.includes(defaultModelPerProvider[p]) ? defaultModelPerProvider[p] : ids[0];
	const kinds = Object.fromEntries(auth.list().map((p) => [p, auth.get(p)?.type]));
	send({ recommended, kinds });
} else if (action === "login") {
	await auth.login(provider, {
		onAuth: ({ url, instructions }) => send({ url, instructions: instructions ?? "" }),
		// The one question asked is for a GitHub Enterprise address. Empty means github.com.
		onPrompt: async (p) => {
			if (p.allowEmpty) return "";
			throw new Error("Sign-in did not finish.");
		},
		onProgress: () => {},
	});
	const problem = auth.drainErrors()[0];
	if (problem) throw problem;
	send({ done: true });
}
process.exit(0);
