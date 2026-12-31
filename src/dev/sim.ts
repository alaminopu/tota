/** A stand-in for the engine: plays a believable task, so every button in the browser demo does something. */
import { emit } from '@tauri-apps/api/event';
import { queueOf } from '../lib/queue';
import { taskOf } from '../lib/parts';
import type { Boot, Changes, Desk, Integration, Message, Routine, Run, StartRequest } from '../lib/types';
import { PLAN_TITLE } from '../lib/plan';
import { briefFor } from './brief';
import { wait } from './pace';
import { PARTS } from './research';

const PLAN = `1. Apply each line's discount in \`total()\`
2. Round once per line, so cents never drift
3. Add a test that fails without the fix

**Verify:** run \`bun test cart\``;

const DONE = `The cart total now applies each line's discount.

- \`total()\` rounds **once per line**
- Added a test that failed before the change`;

export function simulate({ boot, transcript, changes, integrations, desk }: { boot: Boot; transcript: Record<string, Message[]>; changes: Changes; integrations: Integration[]; desk: Desk }) {
  const answers = new Map<string, (a: any) => void>();
  // Never the same as an id in the sample data.
  let ids = 0;
  const newId = () => `sim-${++ids}`;
  const find = (id: string) => boot.runs.find((r) => r.id === id)!;
  const show = (r: Run, change: Partial<Run> = {}) => {
    Object.assign(r, change, { updatedAt: Date.now() });
    if (boot.runs.includes(r)) void emit('tota:run', structuredClone(r));
    // Whatever a task does next, the queue may go on.
    if (change.status) queueMicrotask(() => queueNews());
  };
  const say = (r: Run, m: Omit<Message, 'id' | 'at'> & { id?: string }) => {
    const message = { id: newId(), at: Date.now(), ...m };
    const all = (transcript[r.id] ??= []);
    const i = all.findIndex((x) => x.id === message.id);
    if (i < 0) all.push(message);
    else all[i] = message;
    void emit('tota:message', { runId: r.id, message });
    return message.id;
  };
  const live = (r: Run) => boot.runs.includes(r) && r.status === 'running';
  const tool = async (r: Run, name: string, text: string, ms: number, ok = true, output = '') => {
    if (!live(r)) return;
    const id = say(r, { role: 'tool', tool: name, text });
    await wait(ms);
    say(r, { id, role: 'tool', tool: name, text, ok: ok && live(r), output });
    if (live(r)) show(r, { steps: r.steps + 1, costUsd: r.costUsd + 0.01 });
    await wait(250);
  };
  const ask = (r: Run, kind: string, payload: Record<string, unknown>) => {
    const id = newId();
    show(r, { status: 'waiting', gates: [{ id, kind, payload }] });
    return new Promise<any>((done) => answers.set(id, done));
  };

  const code = async (r: Run) => {
    await wait(700);
    await tool(r, 'read', 'src/cart/total.ts', 800);
    await tool(r, 'grep', 'discount', 700);
    await tool(r, 'read', 'src/cart/types.ts', 600);
    if (!live(r)) return;
    let reply = r.autopilot ? { approved: true } : await ask(r, 'plan', { plan: PLAN });
    while (!reply.approved) {
      if (r.status === 'stopped') return;
      say(r, { role: 'info', text: `You asked for changes.\n${reply.feedback ?? ''}` });
      show(r, { status: 'running', gates: [] });
      await wait(1500);
      if (!live(r)) return;
      reply = await ask(r, 'plan', { plan: `${PLAN}\n\n**Your note:** ${reply.feedback ?? ''}` });
    }
    if (!r.autopilot) say(r, { role: 'info', text: `You approved the plan.${reply.feedback ? `\n${reply.feedback}` : ''}` });
    show(r, { status: 'running', gates: [] });
    await wait(500);
    await tool(r, 'write', 'src/cart/total.test.ts', 800);
    await tool(r, 'bash', 'bun test cart', 1300, false, '1 failed, 11 passed');
    await tool(r, 'edit', 'src/cart/total.ts', 900);
    await tool(r, 'bash', 'bun test cart', 1400, true, '12 passed');
    if (!live(r)) return;
    say(r, { role: 'assistant', text: DONE });
    await wait(1100);
    if (!live(r)) return;
    show(r, {
      status: 'review', filesChanged: 2, additions: 7, deletions: 1,
      evidence: {
        summary: 'The cart total ignored line discounts. It now applies them per line and rounds once per line.',
        verification: 'Ran the cart tests: 12 passed, including a new one that failed before the change.',
        assumptions: ['Prices are always in cents'], untested: ['Multi-currency carts'], prTitle: 'Apply discounts per line in the cart total',
      },
    });
    if (r.autopilot) {
      await commands.publish_run({ req: { runId: r.id, draft: false } });
      say(r, { role: 'info', text: 'Opened https://github.com' });
    }
  };

  const read = async (r: Run) => {
    await wait(700);
    await tool(r, 'read', 'README.md', 700);
    await tool(r, 'find', 'src/**/*.ts', 700);
    if (!live(r)) return;
    say(r, { role: 'assistant', text: 'This demo has no real agent behind it, so here is a sample answer.\n\n**Storefront** is a small shop: `src/cart` holds pricing, `src/images` resizes pictures, and `src/auth` handles sign-in. The riskiest part is rounding in `src/cart/total.ts`, which has few tests.' });
    show(r, { status: 'done' });
  };

  const research = async (r: Run) => {
    await wait(700);
    await tool(r, 'read', 'src/cart/save.ts', 900);
    await tool(r, 'grep', 'expires', 700);
    if (!live(r)) return;
    say(r, { id: `design-${r.id}`, role: 'tool', tool: 'show_page', text: 'Sharing a cart with a link', ok: true });
    await wait(900);
    if (!live(r)) return;
    show(r, { parts: structuredClone(PARTS) });
    say(r, { role: 'tool', tool: 'submit_parts', text: PARTS.map((p) => p.title).join('\n'), ok: true });
    say(r, { role: 'assistant', text: 'This demo has no real agent behind it, so here is a sample: a design on a page, and the work in parts. Nothing starts until you choose.' });
    show(r, { status: 'done' });
  };

  const pictures: string[] = [];
  const PROMPT = '\x1b[32m➜\x1b[0m  \x1b[36mstorefront\x1b[0m ';
  const terms: Record<string, { key: number; text: string; n: number; line: string }> = {};
  const keep = (all: string[] = []) => all.map((p) => String(pictures.push(p) - 1));

  const waiting = new Map<string, () => void>();
  const begin = (r: Run) => {
    show(r, { status: 'running', line: null, lineWhy: '', lineAt: Date.now() });
    waiting.get(r.id)?.();
    waiting.delete(r.id);
  };
  /** Why a part can't start yet. The same as `blocked` in research.rs. */
  const blocked = (r: Run) => {
    for (const need of r.part?.needs ?? []) {
      const x = boot.runs.find((o) => o.parent === r.parent && o.part?.id === need);
      const bad = !x ? 'What it needs was deleted' : x.outcome === 'discarded' ? `“${x.title}” was discarded` : x.status === 'error' ? `“${x.title}” failed` : x.status === 'stopped' ? `“${x.title}” was stopped` : '';
      if (bad) return `${bad}, so this does not start by itself`;
      if (x!.status !== 'done') return x!.status === 'review' ? `Waits for your decision on “${x!.title}”` : `Waits until “${x!.title}” is done`;
    }
    return '';
  };
  /** The first of each queue starts, or says what it waits for. */
  const queueNews = () => {
    for (const w of new Set(boot.runs.map((r) => r.workspace))) {
      const busy = boot.runs.find((r) => r.workspace === w && r.status === 'running');
      const lined = queueOf(boot.runs, w);
      for (const r of lined) if (blocked(r) && r.lineWhy !== blocked(r)) show(r, { lineWhy: blocked(r) });
      const [first, ...others] = lined.filter((r) => !blocked(r));
      if (!first) continue;
      others.forEach((r) => r.lineWhy && show(r, { lineWhy: '' }));
      if (busy || boot.paused) show(first, { lineWhy: busy ? `Starts after “${busy.title}”` : 'Tota is paused. Resume it first.' });
      else begin(first);
    }
  };
  const start = (req: StartRequest & Pick<Run, 'part'>, play?: (r: Run) => Promise<void>) => {
    const now = Date.now();
    const edits = req.canEdit ?? req.mode === 'code';
    const r: Run = {
      id: newId(), title: req.title ?? req.prompt.split('\n')[0].slice(0, 80), mode: req.mode, allowEdits: edits, autopilot: !!req.autopilot, workspace: req.workspace, status: 'running', createdAt: now, updatedAt: now,
      untrusted: false, costUsd: 0.02, steps: 0, filesChanged: 0, additions: 0, deletions: 0, gates: [], messages: [], baseBranch: 'main', branch: edits ? 'tota/cart-discounts' : undefined,
      model: 'anthropic/claude-sonnet', source: req.source, worktree: edits ? '/w' : undefined, parent: req.parent, research: req.research, part: req.part, setsUp: play === setUp,
    };
    boot.runs.unshift(r);
    say(r, { role: 'user', text: req.prompt, pictures: keep(req.pictures) });
    show(r);
    const go = play ?? (req.research ? research : edits ? code : read);
    if (req.queue) {
      waiting.set(r.id, () => void go(r));
      show(r, { status: 'queued', line: Math.max(0, ...boot.runs.map((x) => x.line ?? 0)) + 1 });
      queueNews();
    } else void go(r);
    return structuredClone(r);
  };

  const server = (s: Integration) => {
    const i = integrations.findIndex((x) => x.id === s.id);
    if (i < 0) integrations.push(s);
    else integrations[i] = s;
    void emit('tota:integrations', structuredClone(integrations));
  };
  const connect = async ({ id }: { id: string }) => {
    const now = () => integrations.find((x) => x.id === id);
    if (!now()) return;
    server({ ...now()!, status: 'connecting', error: null });
    await wait(1200);
    // It may have been removed or changed in the meantime.
    const s = now();
    if (!s) return;
    server({ ...s, status: 'connected', error: null, tools: [{ name: 'search', description: `Search ${s.name}`, readOnly: true }, { name: 'create', description: `Create something in ${s.name}`, readOnly: false }] });
  };
  const routines = (list: Routine[]) => {
    boot.routines = list;
    void emit('tota:routines', structuredClone(list));
  };

  const setUp = async (r: Run) => {
    await wait(700);
    await tool(r, 'read', 'package.json', 900);
    await tool(r, 'bash', 'bun install --frozen-lockfile', 2200, true, '214 packages installed');
    await tool(r, 'bash', 'bun run test', 1800, true, '48 pass\n0 fail');
    if (!live(r)) return;
    boot.howto = { ...boot.howto, [r.workspace]: { setup: 'bun install --frozen-lockfile', check: 'bun run test', run: 'bun run dev --port $PORT', url: '', notes: '', at: Date.now(), runId: r.id } };
    void emit('tota:howto', structuredClone(boot.howto));
    say(r, { role: 'assistant', text: 'The project installs, its 48 tests pass, and the shop starts. Paying needs a `STRIPE_KEY`, which only you can add.' });
    show(r, { status: 'done', worktree: undefined, branch: undefined });
  };

  /** Orders what waits on Today, the way an agent would. */
  const planDay = async (r: Run) => {
    await tool(r, 'your_day', 'Calendar, tools and tasks', 1500);
    await wait(900);
    if (!live(r)) return;
    const left = desk.items.filter((i) => !i.dismissed);
    const by = (kind: string, why: string, last = false) => {
      const all = left.filter((i) => i.kind === kind && i.source.kind !== 'jira' && !boot.runs.some((x) => x.id === i.runId));
      const i = last ? all[all.length - 1] : all[0];
      return i ? [{ key: i.key, kind: i.kind, title: i.title, why, url: i.url, workspace: i.workspace, source: i.source }] : [];
    };
    desk.plan = {
      at: Date.now(), runId: r.id, intro: 'Two people wait for you, so clear those before your 1:1 with Maya. The rest of the afternoon is free for the search fix.',
      steps: [
        ...by('mention', 'Lena is blocked: staging deploys take 20 minutes'),
        ...by('review', 'Lena asked this morning, and it closes a hole in the login', true),
        ...by('error', '48 shoppers hit it since yesterday'),
        ...by('pr', 'Raj left two comments, then it can go out'),
        ...by('issue', 'High priority, and it fits in this afternoon'),
      ],
    };
    say(r, { role: 'tool', tool: 'your_day', text: 'Decisions and follow-ups', ok: true });
    // Planned again, nothing is kept twice.
    if (desk.brief && !desk.brief.recap) desk.brief = briefFor(desk.brief, desk, boot.runs);
    void emit('tota:desk', structuredClone(desk));
    say(r, { role: 'tool', tool: 'your_day', text: 'A plan for today', ok: true });
    show(r, { readDay: true });
    say(r, { role: 'assistant', text: 'Begin with Lena’s question about the staging deploys: it holds up everyone who ships today.' });
    show(r, { status: 'done' });
  };

  const commands: Record<string, (args: any) => unknown> = {
    set_up_project: ({ workspace }) => start({ prompt: 'Set this project up, so that later tasks can start right away.', title: `Set up ${workspace.split('/').pop()}`, mode: 'code', workspace }, setUp),
    start_run: ({ req }) => (req.title === PLAN_TITLE ? { ...start(req, planDay), setsUp: false } : start(req)),
    clear_plan: () => {
      desk.plan = null;
      void emit('tota:desk', structuredClone(desk));
    },
    change_note: ({ id, op }) => {
      const b = desk.brief!;
      if (op === 'remove') Object.assign(b, { decisions: b.decisions.filter((n) => n.id !== id), followUps: b.followUps.filter((n) => n.id !== id) });
      else b.followUps.find((n) => n.id === id)!.doneAt = op === 'done' ? Date.now() : null;
      void emit('tota:desk', structuredClone(desk));
    },
    start_desk_item: ({ key }) => {
      const i = desk.items.find((x) => x.key === key)!;
      const mode = i.kind === 'review' ? 'review' : i.kind === 'issue' ? 'code' : 'ask';
      const r = start({ prompt: i.detail || i.title, title: i.kind === 'review' ? `Review PR ${i.source.label}: ${i.title}` : `${i.source.label} ${i.title}`, mode, workspace: i.workspace, source: i.source });
      i.runId = r.id;
      void emit('tota:desk', structuredClone(desk));
      return r;
    },
    dismiss_desk_item: ({ key, away }) => {
      desk.items.find((x) => x.key === key)!.dismissed = away;
      void emit('tota:desk', structuredClone(desk));
    },
    refresh_desk: () => {
      for (const i of desk.items) if (!i.workspace && (i.workspace = boot.config.desk.projects[i.source.label.split('-')[0]] ?? '')) i.held = null;
      void emit('tota:desk', structuredClone(desk));
    },
    send_proposal: async ({ id, proposal, body }) => {
      await wait(700);
      const r = find(id);
      show(r, { proposals: r.proposals!.map((p) => (p.id === proposal ? { ...p, body, state: 'sent', url: 'https://example.com' } : p)) });
    },
    post_pr_review: async ({ req }) => {
      await wait(700);
      const r = req.proposal && find(req.run);
      if (r) show(r, { proposals: r.proposals!.map((p: { id: string }) => (p.id === req.proposal ? { ...p, body: req.body, state: 'sent', url: req.url } : p)) });
      return req.url;
    },
    dismiss_proposal: ({ id, proposal }) => {
      const r = find(id);
      show(r, { proposals: r.proposals!.map((p) => (p.id === proposal ? { ...p, state: 'dismissed' } : p)) });
    },
    set_access: ({ id, autopilot, noAsk }) => {
      const r = find(id);
      show(r, { autopilot, noAsk });
      const gate = r.gates[0];
      if (noAsk && gate?.payload.auto) commands.answer_gate({ id, gate: gate.id, response: { approved: true } });
    },
    look_after: ({ id, on }) => show(find(id), { care: on, autoHeld: false }),
    open_term: ({ id }) => {
      const t = (terms[id] ??= { key: 1, text: PROMPT, n: 0, line: '' });
      return { key: t.key, text: t.text, n: t.n, ended: false, copy: !!find(id).worktree };
    },
    resize_term: () => undefined,
    write_term: ({ id, text }) => {
      const t = terms[id];
      let out = '';
      for (const c of text) {
        if (c === '\r') {
          const said = !t.line.trim() ? '' : t.line.trim() === 'git status' ? 'On branch \x1b[36mtota/cart-discounts\x1b[0m\r\nChanges not staged for commit:\r\n  \x1b[31mmodified:   src/cart/total.ts\x1b[0m\r\n' : 'This demo has no real shell behind it.\r\n';
          out += `\r\n${said}${PROMPT}`;
          t.line = '';
        } else if (c === '\x7f') {
          if (t.line) out += '\b \b';
          t.line = t.line.slice(0, -1);
        } else if (c >= ' ') {
          t.line += c;
          out += c;
        }
      }
      t.text += out;
      void emit('tota:term', { id, key: t.key, n: ++t.n, text: out, ended: false });
    },
    get_picture: ({ name }) => pictures[+name],
    send_message: ({ id, text, edits, pictures }) => {
      const r = find(id);
      if (edits) show(r, { allowEdits: true, autopilot: edits.autopilot, noAsk: edits.noAsk, worktree: '/w', branch: 'tota/ask' });
      say(r, { role: 'user', text, pictures: keep(pictures) });
      if (r.status === 'running') return;
      // A message to a task that is waiting for you is your answer to it.
      const gate = r.gates[0]?.id;
      if (answers.has(gate)) return commands.answer_gate({ id, gate, response: { approved: false, feedback: text } });
      show(r, { status: 'running', gates: [] });
      if (edits) return void code(r);
      void wait(1500).then(() => {
        if (!live(r)) return;
        say(r, { role: 'assistant', text: 'This demo has no real agent behind it. In the app, your message steers the same task and the changes update.' });
        show(r, { status: r.filesChanged ? 'review' : 'done' });
      });
    },
    try_again: ({ id, model }) => {
      const r = find(id);
      say(r, { role: 'info', text: model ? `Trying again with ${model.split('/').pop()}.` : 'Trying again.' });
      show(r, { status: 'running', model: model ?? r.model });
      void wait(1500).then(() => live(r) && (say(r, { role: 'assistant', text: 'It worked this time.' }), show(r, { status: 'done' })));
    },
    answer_gate: ({ id, gate, response }) => {
      const waiting = answers.get(gate);
      answers.delete(gate);
      if (waiting) return waiting(response);
      const r = find(id);
      show(r, { status: 'running', gates: [] });
      void wait(3000).then(() => live(r) && show(r, { status: 'done' }));
    },
    start_parts: async ({ id, parts }) => {
      await wait(300);
      const r = find(id);
      for (const p of r.parts!.filter((x) => parts.includes(x.id) && !taskOf(boot.runs, id, x))) {
        const made = start({ prompt: p.text, title: p.title, mode: 'code', workspace: r.workspace, parent: id, queue: true, part: { id: p.id, needs: p.needs } });
        show(r, { parts: r.parts!.map((x) => (x.id === p.id ? { ...x, run: made.id } : x)) });
      }
    },
    save_part: ({ id, part }) => show(find(id), { parts: find(id).parts!.map((p) => (p.id === part.id ? part : p)) }),
    remove_part: ({ id, part }) => show(find(id), { parts: find(id).parts!.filter((p) => p.id !== part).map((p) => ({ ...p, needs: p.needs.filter((n) => n !== part) })) }),
    change_queue: ({ op, ids }) => {
      const r = find(ids[0]);
      if (op === 'order') queueOf(boot.runs, r.workspace).map((x) => x.line).forEach((line, i) => show(find(ids[i]), { line }));
      else if (op === 'remove') commands.delete_run({ id: r.id });
      else begin(r);
      queueNews();
    },
    stop_run: ({ id }) => {
      const r = find(id);
      const gate = r.gates[0]?.id;
      show(r, { status: 'stopped', gates: [] });
      say(r, { role: 'info', text: 'You stopped this task.' });
      answers.get(gate)?.({ approved: false });
      answers.delete(gate);
    },
    set_paused: ({ paused }) => {
      boot.paused = paused;
      if (paused) for (const r of boot.runs.filter((x) => ['running', 'waiting', 'queued'].includes(x.status) && x.line == null)) commands.stop_run({ id: r.id });
      queueNews();
    },
    pr_target: async ({ id }) => {
      await wait(400);
      const r = find(id);
      return r.pr?.state === 'OPEN' ? null : { base: 'main', commits: r.headSha && r.headSha !== r.baseSha ? ['Tidy the cart styles', 'Start on discounts'] : [] };
    },
    publish_run: async ({ req }) => {
      await wait(1300);
      const pr = { url: 'https://github.com', number: 218, state: 'OPEN', isDraft: req.draft, checks: 'pending' as const, review: 'REVIEW_REQUIRED' };
      const r = find(req.runId);
      show(r, { status: 'done', outcome: 'pr', settledTree: changes.tree, pr });
      void wait(2600).then(() => show(r, { pr: { ...pr, checks: 'pass' } }));
      return { pr };
    },
    apply_run: ({ id, tree }) => show(find(id), { status: 'done', outcome: 'applied', appliedTree: tree, settledTree: tree }),
    discard_run: ({ id }) => show(find(id), { status: 'done', outcome: 'discarded', filesChanged: 0, additions: 0, deletions: 0 }),
    archive_runs: ({ ids, on }) => boot.runs.filter((r) => ids.includes(r.id)).forEach((r) => show(r, { archived: on })),
    delete_run: ({ id }) => {
      boot.runs.splice(boot.runs.indexOf(find(id)), 1);
      void emit('tota:run-deleted', { id });
    },
    mark_seen: ({ ids: seen }) => boot.runs.filter((r) => seen.includes(r.id)).forEach((r) => show(r, { seen: true })),
    save_routine: ({ routine }) => {
      const r = routine.id ? routine : { ...routine, id: newId(), createdAt: Date.now() };
      routines(boot.routines.some((x) => x.id === r.id) ? boot.routines.map((x) => (x.id === r.id ? r : x)) : [...boot.routines, r]);
    },
    delete_routine: ({ id }) => routines(boot.routines.filter((r) => r.id !== id)),
    run_routine: ({ id }) => {
      const r = boot.routines.find((x) => x.id === id)!;
      const made = start({ prompt: r.instruction, title: r.title, mode: r.mode, workspace: r.workspace });
      show(find(made.id), { routineId: id });
      routines(boot.routines.map((x) => (x.id === id ? { ...x, lastFiredAt: Date.now(), history: [...(x.history ?? []), { at: Date.now(), title: r.title, runId: made.id, times: 1 }] } : x)));
      return made;
    },
    save_integration: ({ server: s }) => {
      const old = integrations.find((x) => x.id === s.id);
      const next: Integration = { status: 'off', tools: [], hasToken: false, envNames: [], ...old, ...s, id: s.id || newId() };
      server(next);
      return structuredClone(next);
    },
    remove_integration: ({ id }) => {
      integrations.splice(integrations.findIndex((x) => x.id === id), 1);
      void emit('tota:integrations', structuredClone(integrations));
    },
    connect_integration: connect,
    sign_in_integration: connect,
    save_secret: () => boot.secrets,
    test_pi_connection: async () => (await wait(900), { ok: true, message: 'Works. This is a demo, so nothing was sent.' }),
  };
  return commands;
}
