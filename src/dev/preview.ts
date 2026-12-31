/** Sample data for viewing the UI in a browser and for the website's demo. Never part of the app itself. */
import { emit } from '@tauri-apps/api/event';
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import type { Boot, Changes, Desk, DeskItem, FlowGoal, FlowStep, Integration, Message, Report, Run } from '../lib/types';
import { dayKey } from '../lib/desk';
import { briefFor, lastDay } from './brief';
import { HEAD, prFile, prView } from './pr';
import { simulate } from './sim';

const now = Date.now();
const ws = '/Users/you/projects/storefront';
const run = (r: Partial<Run>): Run => ({
  id: 'x', title: '', mode: 'code', workspace: ws, status: 'done', createdAt: now - 3e6, updatedAt: now - 6e5, untrusted: false,
  costUsd: 0.21, steps: 14, filesChanged: 0, additions: 0, deletions: 0, gates: [], messages: [], baseBranch: 'main', model: 'anthropic/claude-sonnet', ...r,
});
const msg = (id: string, role: Message['role'], text: string, more: Partial<Message> = {}): Message => ({ id, role, text, at: now, ...more });

const diff = `diff --git a/src/cart/total.ts b/src/cart/total.ts
index 1..2 100644
--- a/src/cart/total.ts
+++ b/src/cart/total.ts
@@ -8,7 +8,9 @@ export function total(items: Item[]) {
   let sum = 0;
   for (const item of items) {
-    sum += item.price * item.qty;
+    // Prices are in cents, so round once per line, not at the end.
+    const line = Math.round(item.price * item.qty * (1 - item.discount));
+    sum += line;
   }
   return sum;
 }
diff --git a/src/cart/total.test.ts b/src/cart/total.test.ts
new file mode 100644
--- /dev/null
+++ b/src/cart/total.test.ts
@@ -0,0 +1,4 @@
+import { total } from './total';
+test('applies a discount per line', () => {
+  expect(total([{ price: 999, qty: 3, discount: 0.1 }])).toBe(2697);
+});
`;
const totalFile = `import type { Item } from './types';

/** What a cart costs, in cents. */
export const EMPTY = 0;

// Used by the cart page and at checkout.
export function total(items: Item[]) {
  let sum = 0;
  for (const item of items) {
    // Prices are in cents, so round once per line, not at the end.
    const line = Math.round(item.price * item.qty * (1 - item.discount));
    sum += line;
  }
  return sum;
}
`;
const changes: Changes = {
  tree: 'abc', diff, warnings: ['Touches sensitive paths: src/cart/total.ts'],
  files: [
    { path: 'src/cart/total.ts', status: 'M', additions: 3, deletions: 1 },
    { path: 'src/cart/total.test.ts', status: 'A', additions: 4, deletions: 0 },
  ],
};

const report: Report = {
  verdict: 'changes',
  summary: 'Adds carts that signed-in shoppers can save and reopen later. The storage and the page are solid, but any signed-in user can open someone else’s cart.',
  walkthrough: [
    { title: 'A new table holds saved carts', text: 'Each row keeps the owner, the items as JSON and a name. There is an index on the owner, which the list page needs.', files: ['migrations/0042_saved_carts.sql'] },
    { title: 'Saving and loading', text: '`saveCart()` copies the open cart and `loadCart()` puts it back. **Prices are looked up again** when a cart is loaded, so an old cart never sells at an old price.', files: ['src/cart/save.ts', 'src/cart/price.ts'] },
    { title: 'The page', text: 'A list with rename and delete. Deleting asks first.', files: ['src/pages/saved-carts.tsx'] },
  ],
  tried: 'Installed it, ran the cart tests (**31 passed**) and saved a cart in the running app.\n\n- Signed in as a second shopper and opened `/saved-carts/1`: it showed the first shopper’s cart.\n- Removed a product that was in a saved cart: the page showed an error.',
  findings: [
    { severity: 'critical', title: 'Anyone signed in can open any saved cart', file: 'src/cart/save.ts', line: 42, detail: '`loadCart(id)` looks the cart up by id alone. Ids count up from 1, so trying the next number shows another shopper’s cart.', fix: 'Look it up by owner too:\n\n```ts\ndb.carts.find({ id, ownerId: user.id })\n```' },
    { severity: 'warning', title: 'A deleted product breaks the whole cart', file: 'src/cart/price.ts', line: 18, detail: '`priceOf()` throws when the product is gone, so the page shows an error instead of the other items.', fix: 'Skip the missing item and tell the shopper it is no longer sold.' },
    { severity: 'nit', title: 'The list is not sorted', file: 'src/pages/saved-carts.tsx', line: 31, detail: 'Carts come back in whatever order the database likes.', fix: 'Sort by when they were saved, newest first.' },
  ],
};
const reviewText = `Adds carts that signed-in shoppers can save and reopen later. The storage and the page are solid, but any signed-in user can open someone else’s cart.

**Critical** \`src/cart/save.ts:42\` Anyone signed in can open any saved cart. Look it up by owner too.

**Warning** \`src/cart/price.ts:18\` A deleted product breaks the whole cart. Skip the missing item and tell the shopper.`;

const runs: Run[] = [
  run({ id: 'plan', title: 'ENG-103 Offset file race in the resume path', status: 'waiting', worktree: '/w', updatedAt: now - 12e4,
    source: { kind: 'linear', id: 'i1', label: 'ENG-103', url: 'https://linear.app' },
    gates: [{ id: 'g', kind: 'plan', payload: { plan: '1. Write the offset to a temp file and rename it in `resume.ts`\n2. Add a test that interrupts a write\n\n**Verify:** run `bun test resume` 50 times\n\n**Risk:** rename is not atomic across filesystems' } }] }),
  run({ id: 'cmd', title: '#incidents: checkout is slow since the deploy', status: 'waiting', worktree: '/w', updatedAt: now - 3e5, untrusted: true,
    gates: [{ id: 'g', kind: 'command', payload: { command: 'bun run test checkout', reason: 'This task goes by what other people wrote, so each command needs your OK', auto: true, kinds: ['outside'] } }] }),
  run({ id: 'rev', title: 'Apply discounts per line in the cart total', status: 'review', worktree: '/w', headSha: 'a', baseSha: 'b', filesChanged: 2, additions: 7, deletions: 1,
    evidence: { summary: 'The cart total ignored line discounts. It now applies them per line and rounds once per line.', verification: 'Ran the cart tests: 12 passed, including a new one that failed before the change.', assumptions: ['Prices are always in cents'], untested: ['Multi-currency carts'], prTitle: 'Apply discounts per line in the cart total' } }),
  run({ id: 'tool', title: 'Fix the null cart crash from Sentry', workspace: '/Users/you/projects/api', status: 'waiting', worktree: '/w', updatedAt: now - 5e5,
    gates: [{ id: 'g', kind: 'tool', payload: { server: 'Sentry', tool: 'update_issue', arguments: { issueId: 'API-41', status: 'resolved' }, reason: 'Can make changes in Sentry' } }] }),
  run({ id: 'reply', title: '#support: Receipt email shows the wrong total', mode: 'ask', untrusted: true, updatedAt: now - 9e5, source: { kind: 'slack', id: '1', label: '#support', channel: 'C1', ts: '1' },
    proposals: [{ id: 'p1', kind: 'slack_reply', target: '#support', title: '', state: 'ready', url: '', body: 'Thanks Sam, found it. The email adds up the items before the coupon is taken off, so it shows the full price. The amount we charged is right.\n\nThe fix is small. I will have it out today.' }] }),
  run({ id: 'err', title: 'Summarize this repository', mode: 'ask', status: 'error', costUsd: 0, steps: 0 }),
  run({ id: 'go', title: 'Move the image pipeline to sharp', status: 'running', worktree: '/w', updatedAt: now }),
  run({ id: 'pr', title: 'Retry failed webhooks with backoff', outcome: 'pr', care: true, watch: { at: now - 6e4, text: 'Waits for reviewers to resolve 2 comments.', trouble: false }, worktree: '/w', filesChanged: 2, additions: 88, deletions: 12,
    pr: { url: 'https://github.com/you/storefront/pull/212', number: 212, state: 'OPEN', isDraft: true, checks: 'pass', review: 'REVIEW_REQUIRED' } }),
  run({ id: 'rv', routineId: 'r', title: 'Review PR #209: Add saved carts', mode: 'review', updatedAt: now - 24e5, source: { kind: 'github', id: '209', label: 'PR #209', url: 'https://github.com/you/storefront/pull/209' }, reviewedSha: HEAD, report,
    proposals: [{ id: 'p2', kind: 'pr_review', target: 'PR #209', title: '', state: 'ready', url: '', body: reviewText }] }),
  ...(import.meta.env.MODE === 'site' || new URLSearchParams(location.search).has('page') ? [run({ id: 'ex', title: 'Explain PR #209: Add saved carts', mode: 'ask', updatedAt: now - 9e5, source: { kind: 'github', id: '209', label: 'PR #209', url: 'https://github.com/you/storefront/pull/209' } })] : []),
];
const transcript: Record<string, Message[]> = {
  go: [
    { ...msg('1', 'user', 'Move the image pipeline to sharp.'), at: now - 14e4 },
    { ...msg('d1', 'info', 'You approved the plan.\nKeep the old output sizes.'), at: now - 9e4 },
    { ...msg('d2', 'info', 'Declined: rm -rf public/cache'), at: now - 34e3 },
    msg('t1', 'tool', 'src/images/resize.ts', { tool: 'read', ok: true, output: '…' }),
    msg('t2', 'tool', 'src/images/resize.ts', { tool: 'edit', ok: true }),
    msg('t3', 'tool', 'bun test images', { tool: 'bash' }),
  ],
  rev: [
    msg('1', 'user', 'The cart total ignores line discounts. Fix it.'),
    msg('2', 'assistant', 'I’ll look at how the total is calculated first.'),
    ...['src/cart/total.ts', 'src/cart/types.ts', 'src/cart/index.ts'].map((f, i) => msg(`r${i}`, 'tool', f, { tool: 'read', ok: true, output: '…' })),
    msg('b1', 'tool', 'bun test cart', { tool: 'bash', ok: false, output: '1 failed, 11 passed' }),
    msg('e1', 'tool', 'src/cart/total.ts', { tool: 'edit', ok: true }),
    msg('b2', 'tool', 'bun test cart', { tool: 'bash', ok: true, output: '12 passed' }),
    msg('b3', 'tool', 'Cart with a discount on one line', { tool: 'look', ok: true, output: 'http://localhost:51840/cart · Cart\nNo errors in its console.' }),
    msg('b4', 'tool', 'The same cart on a phone', { tool: 'look', ok: true, output: 'http://localhost:51840/cart · Cart\nNo errors in its console.' }),
    msg('3', 'assistant', 'The total now applies each line’s discount.\n\n- `total()` rounds **once per line**\n- Added a test that failed before the change\n\n```ts\nconst line = Math.round(item.price * item.qty * (1 - item.discount));\n```'),
  ],
  ex: [msg('1', 'user', 'Explain pull request #209 to me on a page with diagrams.'), msg('pr', 'tool', '#209 diff', { tool: 'pr_read', ok: true }), msg('pg2', 'tool', 'Ways to keep a cart', { tool: 'show_page', ok: true }), msg('pg1', 'tool', 'How saved carts work', { tool: 'show_page', ok: true }), msg('2', 'assistant', 'The page shows how it works. In short:\n\n```mermaid\nstateDiagram-v2\n  [*] --> Open\n  Open --> Saved: save\n  Saved --> Open: reopen\n  Saved --> [*]: 90 days\n```\n\nThe owner is never checked.')],
  pr: [
    msg('1', 'user', 'Webhooks that fail are lost. Try them again, and wait longer each time.'),
    msg('r1', 'tool', 'src/webhooks/send.ts', { tool: 'read', ok: true, output: '…' }),
    msg('e1', 'tool', 'src/webhooks/send.ts', { tool: 'edit', ok: true }),
    msg('b1', 'tool', 'bun test webhooks', { tool: 'bash', ok: true, output: '18 passed' }),
    msg('2', 'assistant', 'A webhook that fails is now sent again up to five times, first after 30 seconds and then after twice as long each time. After the last try it is kept, so you can send it by hand.'),
  ],
  err: [msg('1', 'user', 'Summarize this repository'), msg('2', 'error', 'google/gemini-3.1-pro-preview: API key not valid. Please pass a valid API key.')],
  rv: [msg('1', 'user', 'Review pull request #209.'), msg('b5', 'tool', 'A saved cart, reopened', { tool: 'look', ok: true, output: 'http://localhost:51841/saved-carts/1 · Cart' }), msg('b4', 'tool', 'The same page on a phone', { tool: 'look', ok: true, output: 'http://localhost:51841/saved-carts/1 · Cart' }), msg('2', 'assistant', '**Critical** `src/cart/save.ts:42` Saved carts are looked up by id alone, so any signed-in user can open another user’s cart. Check the owner too.\n\nTo try it:\n\n```bash\n# start with a clean copy\ncd ~/projects/storefront\nfor w in cart api; do cmp .env "../$w/.env"; done\ngit branch -d feat/saved-carts \\\n  perf/faster-carts\n```\n\n```\ngit worktree list --porcelain\n```\n\n**Nit** `src/cart/save.ts:60` Unused import.')],
};

const site = import.meta.env.MODE === 'site' || new URLSearchParams(location.search).has('tour');
/** Which services are connected. Their feeds and what is saved have to say the same. */
const feeds = site ? 'all' : new URLSearchParams(location.search).get('inbox');
const boot: Boot = {
  config: {
    version: 2, activeWorkspace: ws, recentWorkspaces: [ws, '/Users/you/projects/api'], workspaces: { [ws]: { setupCommand: '', runReviews: true } },
    memory: [{ id: 'm', rule: 'Always add a test with a bug fix', workspace: '', createdAt: now }], slackChannels: '', linearTeam: '', jiraProject: '', githubDraftDefault: true, dailyCapUsd: 25,
    maxStepsPerRun: 80, maxConcurrent: 3, maxRoutineRunsPerDay: 20, planGateSensitive: true, sensitivePaths: ['**/auth/**', '**/migrations/**'], sandbox: true, notifications: true, menuBar: true, quickKeys: true, setUpProjects: true, planStarts: false, agent: new URLSearchParams(location.search).has('cc') ? 'claude-code' : '', claudeModel: '', claudeEffort: '', inboxDismissed: {}, desk: { on: !new URLSearchParams(location.search).has('setup'), reviews: 'prepare', issues: 'prepare', mentions: 'prepare', ownPrs: 'prepare', errors: 'prepare', perDay: 12, projects: {}, notes: { errors: 'Look for similar errors and fix them together. Don’t open a second pull request for the same cause.' }, slackUser: new URLSearchParams(location.search).has('nameless') ? '' : 'U2' },
  },
  routines: [{ id: 'r', title: 'Review new pull requests', enabled: true, workspace: ws, mode: 'review', instruction: 'x', createdAt: now, lastFiredAt: now - 9e6, trigger: { kind: 'github', channel: '', keyword: '', label: '', everyMinutes: 0, dailyAt: '' }, lastCheckedAt: now - 5e4,
    history: [...[190, 170, 150, 120, 100].map((h, i) => ({ at: now - h * 36e5, title: `#${70 + i} ${['Cache prices', 'Drop the old cart', 'Add invoices', 'Tidy the footer', 'Rename the tax field'][i]}`, runId: `gone-${i}`, ended: i === 1 ? 'error' as const : 'done' as const, times: 1 })), { at: now - 60 * 36e5, title: '', error: 'GitHub could not be reached. Check your connection.', times: 14 }] },
    { id: 'r2', title: 'Plan my day', enabled: true, workspace: ws, mode: 'ask', instruction: 'x', createdAt: now - 9e6, trigger: { kind: 'schedule', channel: '', keyword: '', label: '', everyMinutes: 0, dailyAt: '08:30' } }],
  howto: new URLSearchParams(location.search).has('setup') ? {} : { [ws]: { setup: 'bun install', check: 'bun run test', run: 'bun run dev --port $PORT', url: '', notes: 'Checkout tests need the fake payment server: bun run fake-pay', at: now - 9e7, runId: runs[0].id } },
  runs, paused: false, spentToday: 1.84, secrets: { slack: feeds === 'all', slackAs: feeds === 'all' ? 'user' : '', linear: feeds !== 'none', jira: feeds === 'all', gitlab: feeds === 'all', gitlabHost: 'gitlab.com', sentry: feeds === 'all', calendar: !new URLSearchParams(location.search).has('setup') }, platform: 'macos', home: '~/.tota',
};

// A task with a workflow: on its way back from the review, and done.
if (new URLSearchParams(location.search).has('flow')) {
  const goal = (text: string, met: FlowGoal['met'], proof: string): FlowGoal => ({ text, met, proof });
  const step = (id: FlowStep['id'], name: string, state: FlowStep['state'], note?: string): FlowStep => ({ id, name, state, note });
  const mark = (s: FlowStep, text: string): Message => ({ ...msg(`m${text}`, 'info', text), step: s });
  const go = boot.runs.find((r) => r.id === 'go')!;
  Object.assign(go, { title: 'Let shoppers save a cart', steps: 31, costUsd: 0.64, flow: { kind: 'feature', round: 1, held: '', goals: [goal('A signed-in shopper can save a cart and open it again', 'yes', 'Saved one, signed out and in, and it was there.'), goal('Nobody else can open that cart', 'no', 'Another account got it by changing the number in the address.'), goal('An empty cart can’t be saved', 'yes', 'The button is off, and the server answers 400.')], steps: [step('plan', 'Plan', 'done', 'You approved'), step('code', 'Code', 'done', '4 files'), step('test', 'Run and test', 'done', '18 passed'), step('review', 'Review', 'failed', '1 problem'), step('fix', 'Fix', 'now', 'Round 1 of 3'), step('pr', 'Pull request', 'todo')] } });
  transcript.go = [
    msg('1', 'user', 'Let shoppers save a cart and open it again later.'),
    mark(step('code', 'Code', 'done'), 'Changed 4 files'),
    mark(step('test', 'Run and test', 'done'), 'bun run test: 18 passed. Opened the page and saved a cart'),
    { ...mark(step('review', 'Review', 'failed'), 'A fresh agent read the changes and found 1 problem. Back to Fix, round 1 of 3.'), output: '**Anyone signed in can open any saved cart** · `src/cart/save.ts:42`\n\n`loadCart(id)` looks the cart up by id alone, so trying the next number shows another shopper’s cart.' },
    mark(step('fix', 'Fix', 'now'), 'Then it is tested and reviewed again'),
    msg('t1', 'tool', 'src/cart/save.ts', { tool: 'edit', ok: true }),
    msg('t2', 'tool', 'bun run test cart', { tool: 'bash' }),
  ];
  const rev = boot.runs.find((r) => r.id === 'rev')!;
  rev.flow = { kind: 'bug', round: 0, held: '', goals: [goal('The total takes each line’s discount into account', 'yes', '3 × $9.99 with 10% off gives $26.97.'), goal('Totals without a discount stay the same', 'yes', 'The 11 older tests pass.')], steps: [step('reproduce', 'Reproduce', 'done', 'Test failed first'), step('fix', 'Fix', 'done', '2 files'), step('test', 'Test', 'done', '12 passed'), step('review', 'Review', 'done', 'No problems'), step('pr', 'Pull request', 'now', 'Your turn')] };
}
if (new URLSearchParams(location.search).has('nested')) boot.config.recentWorkspaces.push(`${ws}/packages/web`, '/Users/you/missing');
// The agent changes Tota itself.
if (new URLSearchParams(location.search).has('own')) {
  const row = (name: string, from: string, to: string, at = '') => ({ at, name, from, to });
  const gate = (area: string, op: string, title: string, rows: object[], text = '', was = '') => ({ id: 'g', kind: 'setting', payload: { area, op, title, rows, text, was, kinds: [] } });
  const at = (id: string) => boot.runs.find((r) => r.id === id)!;
  at('cmd').gates = [gate('settings', '', '', [row('Code tasks start with', 'Edit', 'Autopilot', 'storefront'), row('Let Autopilot merge', 'Off', 'On', 'storefront'), row('Dollars per day', '$25', '$40')])];
  at('plan').gates = [gate('routine', 'add', 'Fix failed builds', [row('Starts', '', 'Every day at 09:00'), row('Does', '', 'Code, on Autopilot'), row('Project', '', 'storefront')], 'Look at the builds on **main** since yesterday. If one failed, find out why and fix it.')];
  at('tool').status = 'waiting';
  at('tool').gates = [gate('task', 'add', 'storefront', [row('Round prices', '', 'Code'), row('Which sizes sell', '', 'Only reads')], '**Round prices**\n\nRound every price to two decimals in `src/cart/total.ts`, and add tests.\n\n---\n\n**Which sizes sell**\n\nFind out which image sizes the shop asks for most.')];
  at('err').status = 'waiting';
  at('err').gates = [gate('task', 'delete', '', [row('Fix rounding in cart totals', '', 'Deleted, with its changes', 'storefront'), row('What does the api accept?', '', 'Deleted', 'api')])];
  const change = (id: string, c: object) => ({ ...msg(id, 'change' as 'info', ''), change: { area: 'settings', op: '', title: '', rows: [], text: '', was: '', undone: false, ...c } }) as Message;
  at('go').status = 'done';
  transcript.go = [
    msg('1', 'user', 'Turn on dark mode, and remember that we never edit old migrations. Also stop the morning check.'),
    change('2', { rows: [row('Theme', 'System', 'Dark')] }),
    change('3', { area: 'rule', op: 'add', rows: [row('Applies to', '', 'storefront')], text: 'Never edit a migration that is already merged. Add a new one instead.' }),
    change('4', { area: 'routine', op: 'edit', title: 'Morning code check', rows: [row('Routine', 'On', 'Off')], undone: true }),
    msg('5', 'assistant', 'All three are done. Undo is next to each of them.'),
    msg('6', 'user', 'Add the api folder, connect Linear, and archive what is done.'),
    change('7', { area: 'project', op: 'add', title: 'api', rows: [row('Folder', '', '/Users/you/projects/api'), row('Setup', '', 'A task finds out how it runs')] }),
    change('8', { area: 'connection', op: 'add', title: 'Linear', rows: [row('Address', '', 'https://mcp.linear.app/mcp'), row('Used by', '', 'Every task')] }),
    change('9', { area: 'task', op: 'archive', rows: [row('Resize pictures', '', 'Archived', 'storefront')] }),
    change('10', { area: 'task', op: 'start_now', fixed: true, rows: [row('Round prices', '', 'Starts now', 'storefront')] }),
  ];
}
if (new URLSearchParams(location.search).has('threads')) {
  const api = '/Users/you/projects/api';
  boot.runs.push(
    run({ id: 'run-t1', title: 'Which image sizes does the API accept?', workspace: api, mode: 'ask', parent: 'go', updatedAt: now - 6e4 }),
    run({ id: 'run-t2', title: 'Accept WebP uploads', workspace: api, status: 'running', worktree: '/w', parent: 'go', reportTo: ['go'], updatedAt: now }),
    run({ id: 'run-t3', title: 'Find who still sends BMP', workspace: api, mode: 'ask', status: 'queued', parent: 'run-t2', reportTo: ['run-t2'], updatedAt: now }),
  );
  boot.runs.find((r) => r.id === 'cmd')!.gates = [{ id: 'g', kind: 'thread', payload: { op: 'start', project: 'api', elsewhere: true, title: 'Find out why payments take 9 seconds', mode: 'ask', message: 'Checkout in the storefront waits 9 seconds on `POST /payments` since the last deploy. Find what changed and why it is slow.', auto: true, kinds: ['read-only threads in api'] } }];
  boot.runs.find((r) => r.id === 'go')!.status = 'done';
  transcript.go = [
    msg('1', 'user', 'Move the image pipeline to sharp. The API has to accept the new sizes too.'),
    { ...msg('2', 'tool', 'Which image sizes does the API accept? in api'), tool: 'threads', ok: true, output: 'Started run-t1, "Which"' },
    { ...msg('3', 'user', 'It accepts PNG and JPEG up to 4,000 pixels, checked in `uploads/limits.ts:12`. WebP is refused.'), from: { id: 'run-t1', title: 'Which image sizes does the API accept?', workspace: api } },
    msg('4', 'assistant', 'The API refuses WebP, which sharp writes by default. I asked a thread in **api** to accept it, and go on once that is done.'),
    { ...msg('5', 'tool', 'Accept WebP uploads in api'), tool: 'threads', ok: true, output: 'Started run-t2, "Accept"' },
  ];
}
if (new URLSearchParams(location.search).has('pr')) boot.runs.find((r) => r.id === 'cmd')!.gates = [{ id: 'g', kind: 'pr', payload: { title: 'Retry checkout when the payment service is slow', body: 'Checkout failed after 2 seconds without an answer. It now waits 10 seconds and tries once more.\n\n**Checked:** `bun test checkout`, 31 passed', base: 'main', commits: ['Log slow payments'], files: 3, additions: 41, deletions: 6, warnings: [], draft: true } }];
const fresh = new URLSearchParams(location.search).has('fresh');
if (fresh) Object.assign(boot, { runs: [], routines: [] });
// The website starts calmer, and its tour makes the discount fix itself.
if (site) {
  // What a picture further down is about: ?threads, ?flow or ?plan.
  const about = { threads: ['go', 'run-t1', 'run-t2', 'run-t3'], flow: ['go'], plan: ['plan'] };
  const more = Object.entries(about).flatMap(([name, ids]) => (new URLSearchParams(location.search).has(name) ? ids : []));
  boot.runs = boot.runs.filter((r) => ['reply', 'pr', 'rv', 'ex', ...more].includes(r.id));
  // Today lists what ended today, also just after midnight.
  for (const r of boot.runs) r.updatedAt = Math.max(r.updatedAt, new Date().setHours(0, 0, 0, 0));
  // The one with a diagram that can't be drawn is for testing.
  transcript.ex = transcript.ex.filter((m) => m.id !== 'pg2');
  changes.warnings = [];
}

const server = (s: Partial<Integration>): Integration => ({ id: 'x', name: '', preset: '', url: 'https://example.com', command: '', enabled: true, status: 'connected', tools: [], hasToken: false, envNames: [], ...s });
const integrations = [
  server({ id: 's1', name: 'Sentry', preset: 'sentry', tools: [
    { name: 'search_issues', description: 'Find issues by text, project or status', readOnly: true },
    { name: 'get_issue_details', description: 'One issue with its latest stack trace', readOnly: true },
    { name: 'update_issue', description: 'Resolve, assign or ignore an issue', readOnly: false },
  ] }),
  server({ id: 's2', name: 'Linear', preset: 'linear', status: 'signin' }),
  server({ id: 's3', name: 'Grafana', preset: 'grafana', url: '', command: 'uvx mcp-grafana', status: 'error', error: 'uvx was not found. Install it first.' }),
];

const at = (h: number, m = 0) => new Date().setHours(h, m, 0, 0);
const task = (i: Partial<DeskItem>): DeskItem => ({ key: i.title!, kind: 'issue', title: '', detail: '', who: '', url: i.source?.kind === 'github' ? i.source.url! : 'https://example.com', source: { kind: 'linear', id: '', label: '' }, workspace: ws, at: now, checks: '', review: '', isDraft: false, priority: 0, state: '', additions: 0, deletions: 0, dismissed: false, team: ['maya', 'raj'].includes(i.who ?? '') || i.kind === 'pr', ...i });
const gh = (n: number) => ({ kind: 'github' as const, id: String(n), label: `#${n}`, url: `https://github.com/you/storefront/pull/${n}` });
const desk: Desk = fresh ? { checkedAt: now, items: [], errors: [], startedToday: 0, open: [], teamNote: '' } : {
  checkedAt: now, startedToday: 3, errors: [], teamNote: '',
  open: [
    task({ kind: 'open', title: 'Show stock levels on the product page', who: 'maya', source: gh(216), checks: 'pass', at: now - 2 * 36e5, team: true }),
    task({ kind: 'open', title: 'Translate the checkout into Dutch', who: 'noor', source: gh(211), checks: 'pending', at: now - 50 * 36e5 }),
  ],
  items: [
    task({ kind: 'review', title: 'Add saved carts', who: 'maya', source: gh(209), checks: 'pass', additions: 109, deletions: 1, at: now - 3 * 36e5, runId: 'rv' }),
    task({ kind: 'review', title: 'Bump the image library', who: 'raj', source: gh(214), checks: 'fail', additions: 1, deletions: 1, at: now - 26 * 36e5, viaTeam: true }),
    task({ kind: 'review', title: 'Rate limit the login endpoint', who: 'lena', source: gh(88), checks: 'pass', additions: 74, deletions: 9, at: now - 5 * 36e5, workspace: '/Users/you/projects/api' }),
    task({ kind: 'mention', title: 'Can you take a look at why staging deploys take 20 minutes now?', who: 'Lena', source: { kind: 'slack', id: '2', label: '#eng' }, at: now - 42e5 }),
    task({ kind: 'message', title: 'Hey, do you have a minute?', who: 'Lena', source: { kind: 'slack', id: '3', label: 'Direct message' }, at: now - 6e5 }),
    task({ kind: 'message', title: 'That fixed it for me. Should we add an alert for this?', who: 'Raj', source: { kind: 'slack', id: '4', label: '#incidents' }, at: now - 42e5 }),
    task({ kind: 'pr', title: 'Retry failed webhooks with backoff', source: gh(212), url: 'https://github.com/you/storefront/pull/212', checks: 'pass', review: 'CHANGES_REQUESTED', comments: 2, additions: 88, deletions: 12, at: now - 8e6 }),
    task({ kind: 'pr', title: 'Cache product pages at the edge', source: gh(205), checks: 'fail', review: '', additions: 140, deletions: 31, at: now - 9e6 }),
    task({ kind: 'error', title: "TypeError: Cannot read properties of undefined (reading 'total')", state: '312 events, 48 users', priority: 2, source: { kind: 'sentry', id: '4401', label: 'STOREFRONT-4F' }, at: now - 108e5 }),
    task({ kind: 'issue', title: 'Search ignores accents in product names', state: 'Todo', priority: 2, source: { kind: 'linear', id: 'i3', label: 'ENG-112' }, at: now - 36e5 }),
    task({ kind: 'issue', title: 'Refunds over €500 need a second approval', state: 'Todo', priority: 1, source: { kind: 'jira', id: 'i4', label: 'PAY-31' }, workspace: '', held: 'Choose a project for PAY', at: now - 72e5 }),
    task({ kind: 'issue', title: 'Capacity model refresh for Q2', state: 'Backlog', priority: 0, source: { kind: 'linear', id: 'i2', label: 'ENG-107' }, at: now - 9e7 }),
  ],
};
const events = [
  { id: 'e0', title: 'Noor is on holiday', start: at(0), end: at(24), allDay: true, location: '', join: '' },
  { id: 'e1', title: 'Standup', start: at(9, 30), end: at(9, 45), allDay: false, location: '', join: 'https://meet.google.com/x' },
  { id: 'e2', title: 'Checkout redesign review', start: now - 12e5, end: now + 15e5, allDay: false, location: 'Room 4', join: 'https://meet.google.com/x' },
  { id: 'e3', title: '1:1 with Maya', start: now + 75e5, end: now + 93e5, allDay: false, location: '', join: 'https://zoom.us/j/1' },
].sort((a, b) => a.start - b.start);
const day = (date: string) => {
  const today = date === dayKey(now), weekend = [0, 6].includes(new Date(`${date}T12:00`).getDay());
  if (today) return { date, events, runs: [], moments: [], spentUsd: 1.84 };
  if (weekend || date > dayKey(now)) return { date, events: weekend ? [] : [events[1]], runs: [], moments: [], spentUsd: 0 };
  const t = (h: number, m: number) => new Date(`${date}T00:00`).setHours(h, m);
  return {
    date, events: [events.find((e) => e.id === 'e1'), events.find((e) => e.id === 'e3')], spentUsd: 3.1, runs: boot.runs.filter((r) => ['pr', 'rv'].includes(r.id)),
    moments: [
      { at: t(9, 12), action: 'post_review', detail: 'Review PR #209: Add saved carts', runId: 'rv' },
      { at: t(10, 40), action: 'open_pr', detail: 'https://github.com/you/storefront/pull/212', runId: 'pr' },
      { at: t(14, 5), action: 'slack_reply', detail: '#support', runId: null },
    ],
  };
};

// What an agent adds to it comes with a plan.
const planned = !fresh && new URLSearchParams(location.search).has('plan');
if ((!site && !fresh) || planned) desk.brief = { day: lastDay(dayKey(now)), recap: '', facts: { finished: 2, failed: 0, opened: 1, merged: 0, sent: 2 }, decisions: [], followUps: [] };

const sim = simulate({ boot, transcript, changes, integrations, desk });
// ?plan: with a plan for today, of which one thing is done.
if (planned) {
  // The question it asks before it starts something.
  const ask = boot.runs.find((r) => r.id === 'tool');
  if (ask) Object.assign(ask, { title: 'What should I work on?', mode: 'ask', gates: [{ id: 'g', kind: 'day', payload: { kinds: [], items: desk.items.filter((i) => ['ENG-112', 'STOREFRONT-4F'].includes(i.source.label)) } }] });
  const step = (i: DeskItem, why: string) => ({ key: i.key, kind: i.kind, title: i.title, why, url: i.url, workspace: i.workspace, source: i.source });
  const of = (title: string, why: string) => step(desk.items.find((i) => i.title.startsWith(title))!, why);
  desk.brief = briefFor(desk.brief!, desk, boot.runs);
  desk.plan = {
    at: now - 5e6, runId: 'ask', intro: 'Two people wait for you, so clear those before your 1:1 with Maya. The rest of the afternoon is free for the search fix.',
    steps: [
      { key: 'gone', kind: 'message', title: 'Is the sale banner live yet?', why: '', url: '', workspace: ws },
      of('Can you take', 'Lena is blocked: staging deploys take 20 minutes'),
      { key: 'plan', kind: 'task', title: 'ENG-103', why: 'Your OK on the plan is all it waits for', url: '', workspace: ws },
      of('Rate limit', 'Asked this morning, and it closes a hole in the login'),
      of('TypeError', '48 shoppers hit it since yesterday'),
      of('Search ignores', 'High priority, and it fits in this afternoon'),
    ],
  };
}

const PAGE = "<p class=\"lead\">A cart can now be saved and opened again later. Before, it was gone when the browser closed.</p>\n<figure><pre class=\"mermaid\">flowchart LR\n  A[\"Cart page\"] -->|\"Save\"| B[\"save()\"]\n  B --> C{\"Signed in?\"}\n  C -->|yes| D[(\"saved_carts\")]\n  C -->|no| E[\"Ask to sign in\"]\n  D -->|\"Reopen\"| F[\"load(id)\"]\n  F --> A</pre><figcaption>Saving goes through one function. Reopening does not check whose cart it is.</figcaption></figure>\n<div class=\"grid\"><div class=\"card\"><h3>Before</h3><p>The cart lives in the browser. Closing it loses everything.</p></div><div class=\"card\"><h3>Now</h3><p>The cart is a row in <code>saved_carts</code>, and any device can open it.</p></div></div>\n<div class=\"note warn\"><strong>Watch out:</strong> <code>load(id)</code> looks a cart up by id alone, so anyone signed in can open it.</div>\n<h2>How a saved cart is opened</h2>\n<pre class=\"mermaid\">sequenceDiagram\n  actor U as Shopper\n  participant P as Cart page\n  participant S as save.ts\n  participant D as Database\n  U->>P: Opens /saved-carts/1\n  P->>S: load(1)\n  S->>D: find by id\n  D-->>S: cart\n  Note over S: No check of the owner\n  S-->>P: cart\n  P-->>U: Shows the items</pre>\n<h2>The path through the code</h2>\n<ol class=\"steps\"><li><strong>The button</strong> in <code>src/cart/page.tsx</code> calls <code>save()</code>.</li><li><strong>Saving</strong> in <code>src/cart/save.ts</code> writes the items as JSON.</li><li><strong>Opening</strong> reads them back and refreshes the prices.</li></ol>\n<details><summary>The new table</summary><table><tr><th>Column</th><th>Holds</th></tr><tr><td><code>id</code></td><td>A counting number</td></tr><tr><td><code>items</code></td><td>The cart as JSON</td></tr></table></details>\n<script>document.body.textContent = 'a script ran'<\/script><img src=\"https://example.com/x.png\" onerror=\"document.body.textContent = 'a handler ran'\">";

/** What the agent would see: a small shop page. */
const cart = (w: number) => {
  const row = (y: number, name: string, price: string, was = '') =>
    `<rect x="24" y="${y}" width="${w - 48}" height="84" rx="12" fill="#fff" stroke="#e6e2d8"/><rect x="40" y="${y + 16}" width="52" height="52" rx="8" fill="#f0e3c4"/><text x="108" y="${y + 49}" font-size="17" fill="#26241f">${name}</text><text x="${w - 44}" y="${y + 40}" font-size="17" font-weight="600" text-anchor="end" fill="#26241f">${price}</text><text x="${w - 44}" y="${y + 62}" font-size="13" text-anchor="end" fill="#2f7d4f">${was}</text>`;
  return `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="800" font-family="system-ui"><rect width="100%" height="100%" fill="#faf8f3"/><rect width="100%" height="64" fill="#26241f"/><text x="24" y="40" font-size="20" font-weight="700" fill="#fff">Storefront</text><text x="24" y="122" font-size="28" font-weight="700" fill="#26241f">Your cart</text>${row(150, 'Oak desk lamp', '$42.50', '15% off')}${row(250, 'Linen cushion', '$24.00')}${row(350, 'Wall hook', '$9.00')}<text x="${w - 44}" y="484" font-size="22" font-weight="700" text-anchor="end" fill="#26241f">Total $75.50</text><rect x="${w - 214}" y="512" width="170" height="48" rx="10" fill="#2f63e0"/><text x="${w - 129}" y="542" font-size="16" font-weight="600" text-anchor="middle" fill="#fff">Check out</text></svg>`)}`;
};

mockWindows('main');
mockIPC(
  (cmd, args: any) => {
    switch (cmd) {
      case 'boot': return structuredClone(boot);
      case 'wanted': return null;
      case 'quick_keys': return { keys: 'Ctrl+Alt+T', taken: false };
      case 'get_page': return args.message === 'pg2' ? '<p class="lead">Two ways to keep a cart.</p><table><tr><th></th><th>Browser</th><th>Database</th></tr><tr><td>Survives closing</td><td><span class="tag bad">No</span></td><td><span class="tag good">Yes</span></td></tr></table><pre class="mermaid">flowchart LR\n A --> [</pre>' : PAGE;
      case 'get_shot': return cart(args.message === 'b4' ? 390 : 1280);
      case 'pick_folder': return '/Users/you/projects/website';
      case 'save_howto': return emit('tota:howto', { ...boot.howto, [args.workspace]: (boot.howto[args.workspace] = { ...(boot.howto[args.workspace] ?? { setup: '', check: '', run: '', url: '', notes: '' }), ...args.change, runId: null, at: Date.now() }) });
      case 'save_config': return { saved: true, value: structuredClone(Object.assign(boot.config, args.config)) };
      case 'undo_change': {
        const m = transcript[args.id].find((x) => x.id === args.message)!;
        m.change!.undone = true;
        return emit('tota:message', { runId: args.id, message: structuredClone(m) });
      }
      case 'inspect_workspace': {
        // Like the engine: a folder inside a repository opens the repository.
        const path = args.path.replace(/(\/projects\/[^/]+)\/.*/, '$1');
        return { path, name: path.split('/').pop(), exists: !path.includes('missing'), isGit: true, hasCommits: true, branch: 'main', remoteUrl: 'git@github.com:you/storefront.git', changedFiles: 3, agentsMd: '# Storefront\n' };
      }
      case 'get_run': return { ...boot.runs.find((r) => r.id === args.id), messages: transcript[args.id] ?? [msg('1', 'user', 'Do the thing.')] };
      case 'get_changes':
        // This task began from uncommitted edits, so a pull request holds more than the task's own work.
        return args.outgoing
          ? { ...changes, diff: `${diff}diff --git a/notes.md b/notes.md\nnew file mode 100644\n--- /dev/null\n+++ b/notes.md\n@@ -0,0 +1 @@\n+Draft notes\n`, files: [...changes.files, { path: 'notes.md', status: 'A', additions: 1, deletions: 0 }], warnings: ['May contain credentials: notes.md'] }
          : changes;
      case 'get_run_file': return args.path.includes('test') ? changes.diff.split('+++ b/src/cart/total.test.ts\n')[1].split('\n').slice(1).map((l) => l.slice(1)).join('\n') : totalFile;
      case 'get_pr': {
        const item = [...desk.items, ...desk.open].find((i) => i.url === args.url);
        const view = prView(args.url, item?.title ?? 'Add saved carts', item?.who || 'you');
        return new Promise((r) => setTimeout(() => r(view), 350));
      }
      case 'get_pr_file': return prFile(args.path);
      case 'activity': return { spend: Object.fromEntries(
          [1.84, 3.1, 0.6, 0, 0, 4.42, 2.2, 7.9, 1.1, 0.4, 0, 0, 2.7, 3.3, 5.2, 0.9, 1.6, 0, 0, 2.1].map((usd, i) => [new Date(Date.now() - i * 864e5).toLocaleDateString('sv'), usd]),
        ), spentToday: 1.84, audit: [{ at: now, action: 'open_pr', detail: 'https://github.com/you/storefront/pull/212' }] };
      case 'get_pi_config':
        return { binaryPath: '/usr/local/bin/pi', version: '1.12.0', defaultProvider: 'anthropic', defaultModel: '', recommended: fresh ? {} : { anthropic: 'claude-sonnet', 'openai-codex': 'gpt-codex' }, kinds: fresh ? {} : { anthropic: 'api_key', 'openai-codex': 'oauth' }, defaultThinkingLevel: 'medium', outdated: new URLSearchParams(location.search).has('oldpi'), claudeCode: { none: { installed: false, signedIn: false, plan: null }, out: { installed: true, signedIn: false, plan: null } }[new URLSearchParams(location.search).get('claude') ?? ''] ?? { installed: true, signedIn: true, plan: 'max' }, configuredProviders: fresh ? [] : ['anthropic'], models: [{ provider: 'anthropic', model: 'claude-sonnet', context: '200K', thinking: true }] };
      case 'fetch_inbox': {
        // ?inbox=none, ?inbox=all, or two connected services by default.
        const kind = feeds;
        const ago = (h: number) => new Date(Date.now() - h * 3_600_000).toISOString();
        const off = { configured: false, account: '', items: [] };
        if (kind === 'none') return { slack: off, linear: off, jira: off, github: off, gitlab: off, sentry: off };
        return {
          slack: kind !== 'all' ? off : { configured: true, account: 'Acme', note: new URLSearchParams(location.search).has('noscope') ? 'The Slack token is missing the `im:read` permission.' : '', items: [
            { channelId: 'C1', channel: 'support', ts: String(Date.now() / 1000 - 1500), user: 'Sam', text: '@Maya Osei a customer says the receipt email shows the wrong total when a coupon is used. Can someone check?', isBot: false, latest: '', thread: '1', why: 'mention' },
            { channelId: 'D1', channel: 'Direct message', ts: String(Date.now() / 1000 - 2400), latest: String(Date.now() / 1000 - 600), user: 'Lena', text: 'Hey, do you have a minute?\nThe staging deploy hangs on the migration step again.', isBot: false, thread: '', why: 'direct' },
            { channelId: 'C2', channel: 'incidents', ts: String(Date.now() / 1000 - 4200), latest: '', user: 'Raj', text: 'That fixed it for me. Should we add an alert for this?', isBot: false, thread: '9', why: 'thread' },
          ] },
          jira: kind !== 'all' ? off : { configured: true, account: 'acme.atlassian.net', items: [
            { id: '10031', identifier: 'PAY-31', title: 'Refunds over €500 need a second approval', description: '', url: 'https://acme.atlassian.net/browse/PAY-31', priority: 1, state: 'Todo', labels: ['refunds'], assignee: 'You', updatedAt: ago(2) },
          ] },
          sentry: kind !== 'all' ? off : { configured: true, account: 'acme', items: [
            { id: '4401', identifier: 'STOREFRONT-4F', title: "TypeError: Cannot read properties of undefined (reading 'total')", description: '', url: 'https://acme.sentry.io/issues/4401/', priority: 2, state: '312 events, 48 users', labels: ['regressed'], assignee: '', updatedAt: ago(3) },
          ] },
          gitlab: kind !== 'all' ? off : { configured: true, account: 'you', items: [] },
          linear: { configured: true, account: 'You', items: [
            { id: 'i2', identifier: 'ENG-107', title: 'Capacity model refresh for Q2', description: '', url: 'https://linear.app', priority: 2, state: 'Backlog', labels: ['infra'], assignee: 'Raj', updatedAt: ago(5) },
            { id: 'i3', identifier: 'ENG-112', title: 'Search ignores accents in product names', description: '', url: 'https://linear.app', priority: 2, state: 'Todo', labels: ['bug'], assignee: '', updatedAt: ago(1) },
          ] },
          github: { configured: true, account: 'you', items: [
            { number: 209, title: 'Add saved carts', branch: 'saved-carts', url: 'https://github.com/you/storefront/pull/209', author: 'maya', team: true, isDraft: false, checks: 'pass', updatedAt: ago(3) },
            { number: 214, title: 'Bump the image library', branch: 'bump-sharp', url: 'https://github.com/you/storefront/pull/214', author: 'noor', team: false, isDraft: false, checks: 'fail', updatedAt: ago(26) },
          ] },
        };
      }
      case 'get_desk': return structuredClone(desk);
      case 'get_day': return day(args.date);
      case 'slack_channels': return [{ id: 'C1', name: 'eng' }, { id: 'C2', name: 'incidents' }, { id: 'C3', name: 'checkout' }];
      case 'slack_people': return [{ id: 'U1', name: 'Lena Fischer' }, { id: 'U2', name: 'Maya Osei' }, { id: 'U3', name: 'Sam Reed' }];
      case 'list_integrations': return fresh ? [] : integrations;
      default:
        if (cmd in sim) return sim[cmd](args);
        console.info('preview:', cmd, args);
    }
  },
  { shouldMockEvents: true },
);

if (site) void import('./tour');
