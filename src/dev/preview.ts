/** Sample data for viewing the UI in a browser and for the website's demo. Never part of the app itself. */
import { emit } from '@tauri-apps/api/event';
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks';
import type { Boot, Changes, Integration, Message, Run } from '../lib/types';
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
const changes: Changes = {
  tree: 'abc', diff, warnings: ['Touches sensitive paths: src/cart/total.ts'],
  files: [
    { path: 'src/cart/total.ts', status: 'M', additions: 3, deletions: 1 },
    { path: 'src/cart/total.test.ts', status: 'A', additions: 4, deletions: 0 },
  ],
};

const runs: Run[] = [
  run({ id: 'plan', title: 'ENG-103 Offset file race in the resume path', status: 'waiting', worktree: '/w', updatedAt: now - 12e4,
    source: { kind: 'linear', id: 'i1', label: 'ENG-103', url: 'https://linear.app' },
    gates: [{ id: 'g', kind: 'plan', payload: { plan: '1. Write the offset to a temp file and rename it in `resume.ts`\n2. Add a test that interrupts a write\n\n**Verify:** run `bun test resume` 50 times\n\n**Risk:** rename is not atomic across filesystems' } }] }),
  run({ id: 'cmd', title: '#incidents: checkout is slow since the deploy', status: 'waiting', worktree: '/w', updatedAt: now - 3e5, untrusted: true,
    gates: [{ id: 'g', kind: 'command', payload: { command: 'curl -X POST https://api.example.com/flush', reason: 'Sends data to another server' } }] }),
  run({ id: 'rev', title: 'Apply discounts per line in the cart total', status: 'review', worktree: '/w', headSha: 'a', baseSha: 'b', filesChanged: 2, additions: 7, deletions: 1,
    evidence: { summary: 'The cart total ignored line discounts. It now applies them per line and rounds once per line.', verification: 'Ran the cart tests: 12 passed, including a new one that failed before the change.', assumptions: ['Prices are always in cents'], untested: ['Multi-currency carts'], prTitle: 'Apply discounts per line in the cart total' } }),
  run({ id: 'tool', title: 'Fix the null cart crash from Sentry', workspace: '/Users/you/projects/api', status: 'waiting', worktree: '/w', updatedAt: now - 5e5,
    gates: [{ id: 'g', kind: 'tool', payload: { server: 'Sentry', tool: 'update_issue', arguments: { issueId: 'API-41', status: 'resolved' }, reason: 'Can make changes in Sentry' } }] }),
  run({ id: 'err', title: 'Summarize this repository', mode: 'ask', status: 'error', costUsd: 0, steps: 0 }),
  run({ id: 'go', title: 'Move the image pipeline to sharp', status: 'running', worktree: '/w', updatedAt: now }),
  run({ id: 'pr', title: 'Retry failed webhooks with backoff', outcome: 'pr', worktree: '/w', filesChanged: 2, additions: 88, deletions: 12,
    pr: { url: 'https://github.com', number: 212, state: 'OPEN', isDraft: true, checks: 'pass', review: 'REVIEW_REQUIRED' } }),
  run({ id: 'rv', title: 'Review PR #209: Add saved carts', mode: 'review', source: { kind: 'github', id: '209', label: 'PR #209', url: 'https://github.com' } }),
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
    msg('3', 'assistant', 'The total now applies each line’s discount.\n\n- `total()` rounds **once per line**\n- Added a test that failed before the change\n\n```ts\nconst line = Math.round(item.price * item.qty * (1 - item.discount));\n```'),
  ],
  err: [msg('1', 'user', 'Summarize this repository'), msg('2', 'error', 'google/gemini-3.1-pro-preview: API key not valid. Please pass a valid API key.')],
  rv: [msg('1', 'user', 'Review pull request #209.'), msg('2', 'assistant', '**Critical** `src/cart/save.ts:42` Saved carts are looked up by id alone, so any signed-in user can open another user’s cart. Check the owner too.\n\nTo try it:\n\n```bash\n# start with a clean copy\ncd ~/projects/storefront\nfor w in cart api; do cmp .env "../$w/.env"; done\ngit branch -d feat/saved-carts \\\n  perf/faster-carts\n```\n\n```\ngit worktree list --porcelain\n```\n\n**Nit** `src/cart/save.ts:60` Unused import.')],
};

const boot: Boot = {
  config: {
    version: 2, activeWorkspace: ws, recentWorkspaces: [ws, '/Users/you/projects/api'], workspaces: {},
    memory: [{ id: 'm', rule: 'Always add a test with a bug fix', workspace: '', createdAt: now }], slackChannels: '', linearTeam: '', githubDraftDefault: true, dailyCapUsd: 25,
    maxStepsPerRun: 80, maxConcurrent: 3, maxRoutineRunsPerDay: 20, planGateSensitive: true, sensitivePaths: ['**/auth/**', '**/migrations/**'], sandbox: true, notifications: true, inboxDismissed: {}, desk: { on: true, reviews: 'prepare', issues: 'prepare', mentions: 'prepare', ownPrs: 'prepare', perDay: 12, projects: {}, slackUser: '' },
  },
  routines: [{ id: 'r', title: 'Review new pull requests', enabled: true, workspace: ws, mode: 'review', instruction: 'x', createdAt: now, lastFiredAt: now - 9e6, trigger: { kind: 'github', channel: '', keyword: '', label: '', everyMinutes: 0, dailyAt: '' } }],
  runs, paused: false, spentToday: 1.84, secrets: { slack: false, linear: true, calendar: true }, platform: 'macos', home: '~/.tota',
};

if (new URLSearchParams(location.search).has('nested')) boot.config.recentWorkspaces.push(`${ws}/packages/web`, '/Users/you/missing');
const fresh = new URLSearchParams(location.search).has('fresh');
if (fresh) Object.assign(boot, { runs: [], routines: [] });
// The website starts calmer, and its tour makes the discount fix itself.
const site = import.meta.env.MODE === 'site' || new URLSearchParams(location.search).has('tour');
if (site) {
  boot.runs = runs.filter((r) => ['tool', 'pr', 'rv'].includes(r.id));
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

const sim = simulate({ boot, transcript, changes, integrations });

mockWindows('main');
mockIPC(
  (cmd, args: any) => {
    switch (cmd) {
      case 'boot': return structuredClone(boot);
      case 'save_config': return args.config;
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
      case 'activity': return { spend: Object.fromEntries(
          [1.84, 3.1, 0.6, 0, 0, 4.42, 2.2, 7.9, 1.1, 0.4, 0, 0, 2.7, 3.3, 5.2, 0.9, 1.6, 0, 0, 2.1].map((usd, i) => [new Date(Date.now() - i * 864e5).toLocaleDateString('sv'), usd]),
        ), spentToday: 1.84, audit: [{ at: now, action: 'open_pr', detail: 'https://github.com/you/storefront/pull/212' }] };
      case 'get_pi_config':
        return { binaryPath: '/usr/local/bin/pi', version: '1.12.0', defaultProvider: 'anthropic', defaultModel: '', recommended: fresh ? {} : { anthropic: 'claude-sonnet', 'openai-codex': 'gpt-codex' }, kinds: fresh ? {} : { anthropic: 'api_key', 'openai-codex': 'oauth' }, defaultThinkingLevel: 'medium', outdated: new URLSearchParams(location.search).has('oldpi'), configuredProviders: fresh ? [] : ['anthropic'], models: [{ provider: 'anthropic', model: 'claude-sonnet', context: '200K', thinking: true }] };
      case 'fetch_inbox': {
        // ?inbox=none, ?inbox=all, or two connected services by default.
        const kind = site ? 'all' : new URLSearchParams(location.search).get('inbox');
        const ago = (h: number) => new Date(Date.now() - h * 3_600_000).toISOString();
        const off = { configured: false, account: '', items: [] };
        if (kind === 'none') return { slack: off, linear: off, github: off };
        return {
          slack: kind !== 'all' ? off : { configured: true, account: 'Acme', items: [
            { channelId: 'C1', channel: 'support', ts: String(Date.now() / 1000 - 1500), user: 'Sam', text: 'A customer says the receipt email shows the wrong total when a coupon is used. Can someone check?', isBot: false },
          ] },
          linear: { configured: true, account: 'You', items: [
            { id: 'i2', identifier: 'ENG-107', title: 'Capacity model refresh for Q2', description: '', url: 'https://linear.app', priority: 2, state: 'Backlog', labels: ['infra'], assignee: 'Raj', updatedAt: ago(5) },
            { id: 'i3', identifier: 'ENG-112', title: 'Search ignores accents in product names', description: '', url: 'https://linear.app', priority: 2, state: 'Todo', labels: ['bug'], assignee: '', updatedAt: ago(1) },
          ] },
          github: { configured: true, account: 'you', items: [
            { number: 209, title: 'Add saved carts', branch: 'saved-carts', url: 'https://github.com/a/b/pull/209', author: 'maya', isDraft: false, checks: 'pass', updatedAt: ago(3) },
            { number: 214, title: 'Bump the image library', branch: 'bump-sharp', url: 'https://github.com/a/b/pull/214', author: 'raj', isDraft: false, checks: 'fail', updatedAt: ago(26) },
          ] },
        };
      }
      case 'list_integrations': return fresh ? [] : integrations;
      default:
        if (cmd in sim) return sim[cmd](args);
        console.info('preview:', cmd, args);
    }
  },
  { shouldMockEvents: true },
);

if (site) void import('./tour');
