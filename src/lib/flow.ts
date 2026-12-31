import type { Config, Flow, FlowReview, FlowStep, Run, Shared, StartRequest, Workflow } from './types';
import { isActive } from './format';
import { prLabel } from './pr';
import BUILTIN from './workflows.json';

/** Tota's own workflows. The engine reads the same file. */
export const TOTAS = BUILTIN as Workflow[];
/** Reserved: no workflow, and the project's own. */
export const NONE = 'none';
export const USUAL = 'usual';
export const MAX_REVIEWS = 5;
export const MAX_ROUNDS = 5;

type Has = Pick<Config, 'workflows'>;

/** Tota's own with what you changed, then yours, and then those of the project that you agreed to. The same as `all` in workflow.rs. */
export function workflowsOf(c: Has | null | undefined, shared: Workflow[] = []): Workflow[] {
  const saved = c?.workflows ?? [];
  return [...TOTAS.map((t) => saved.find((w) => w.id === t.id) ?? t), ...saved.filter((w) => !TOTAS.some((t) => t.id === w.id)), ...shared];
}

/** What a new Code task in this project goes through: a workflow's id, or `none`. */
export function usualOf(c: Pick<Config, 'workflows' | 'workspaces'> | null | undefined, path: string | undefined, shared?: Workflow[]): string {
  const own = (path && c?.workspaces[path]?.workflow) || TOTAS[0].id;
  return own === NONE || workflowsOf(c, shared).some((w) => w.id === own) ? own : TOTAS[0].id;
}

export const withWorkflow = (c: Has, w: Workflow): Workflow[] => {
  const saved = c.workflows ?? [];
  return saved.some((x) => x.id === w.id) ? saved.map((x) => (x.id === w.id ? w : x)) : [...saved, w];
};
/** Yours is gone, and one of Tota's is as it was. */
export const withoutWorkflow = (c: Has, id: string): Workflow[] => (c.workflows ?? []).filter((w) => w.id !== id);

// ---- what a project shares --------------------------------------------------

export const MAIN_FILE = '.tota/workflows.json';
/** It comes from the project's file. Nobody's own can have such an id. */
export const isShared = (id: string) => id.startsWith('project:');

export type SharedItem = { id: string; /** On the main branch. Null: gone from there. */ now: Workflow | null; /** What tasks use. */ used: Workflow | null; state: 'asks' | 'used' | 'refused' };
/** Each one the project shares or the user still uses, and whether it waits for their word. */
export function sharedList(s: Shared | undefined): SharedItem[] {
  if (!s) return [];
  const same = (a: Workflow | null, b: Workflow | null) => JSON.stringify(a) === JSON.stringify(b);
  return [...new Set([...s.there, ...s.agreed].map((w) => w.id))].map((id) => {
    const [now, used] = [s.there, s.agreed].map((all) => all.find((w) => w.id === id) ?? null);
    return { id, now, used, state: same(now, used) ? 'used' : id in s.no && same(s.no[id], now) ? 'refused' : 'asks' };
  });
}

/** Everything that is different between two versions of a workflow. Nothing only if they read the same. `long`: a text of several lines. */
export function changesOf(was: Workflow, now: Workflow): { name: string; from: string; to: string; long?: boolean }[] {
  const row = (name: string, of: (w: Workflow) => string, long?: boolean) => ({ name, from: of(was), to: of(now), long });
  // Then only their ids can be different, which nobody reads.
  const reads = (w: Workflow) => JSON.stringify(w.reviews.map((r) => [r.name, r.notes, r.model]));
  const same = reads(was) === reads(now);
  // Each with what it was before: the one with its id, or else one that is left with its name.
  const left = was.reviews.filter((r) => !now.reviews.some((n) => n.id === r.id));
  const pairs: { old?: FlowReview; next?: FlowReview }[] = now.reviews.map((next) => {
    const at = left.findIndex((r) => r.name === next.name);
    return { next, old: was.reviews.find((r) => r.id === next.id) ?? (at < 0 ? undefined : left.splice(at, 1)[0]) };
  });
  const places = same ? [] : pairs.flatMap((p) => (p.old ? [was.reviews.indexOf(p.old) + 1] : []));
  // Reviews can have the same name, and then it takes the place to tell them apart.
  const called = ({ old, next }: (typeof pairs)[number]) => {
    const [r, all] = next ? [next, now.reviews] : [old!, was.reviews];
    return `${r.name}${all.filter((x) => x.name === r.name).length > 1 ? ` (${all.indexOf(r) + 1})` : ''}`;
  };
  const model = (r?: FlowReview) => (r ? r.model || 'The task’s own' : 'None');
  const all = same ? [] : [...pairs, ...left.map((old) => ({ old, next: undefined }))];
  return [
    row('Name', (w) => w.name),
    row('Starts with', (w) => (w.start === 'bug' ? 'A failing test' : 'A plan')),
    row('Run and test', (w) => (w.test ? 'On' : 'Off')),
    row('Reviews', (w) => w.reviews.map((r) => r.name).join(', ') || 'None'),
    { name: 'Order of the reviews, by their old places', from: [...places].sort().join(', '), to: places.join(', ') },
    ...all.map((p) => ({ name: `Model for ${called(p)}${p.next ? '' : ' (gone)'}`, from: model(p.old), to: model(p.next) })),
    row('Goes back to fix', (w) => (w.rounds === 1 ? 'Once' : `Up to ${w.rounds} times`)),
    row('Instructions', (w) => w.notes, true),
    ...all.map((p) => ({ name: `What ${called(p)} ${p.next ? 'looks' : 'looked'} at`, from: p.old?.notes ?? '', to: p.next?.notes ?? '', long: true })),
  ].filter((r) => r.from !== r.to);
}

/** The lines that went and came, without those before and after them that stayed. */
export function linesOf(from: string, to: string): { gone: string; added: string } {
  const [a, b] = [from.split('\n'), to.split('\n')];
  while (a.length && b.length && a[0] === b[0]) (a.shift(), b.shift());
  while (a.length && b.length && a.at(-1) === b.at(-1)) (a.pop(), b.pop());
  return { gone: a.join('\n'), added: b.join('\n') };
}

/** The task that puts one of yours in a project's file. It goes the way of any change there. */
export function shareTask(w: Workflow, workspace: string): StartRequest {
  const title = `Share the workflow “${w.name}” with the project`;
  const prompt = `${title}, so that everyone who works on it in Tota can use it.

\`${MAIN_FILE}\` holds a JSON list of workflows. Make the file if it isn't there. If the list already has an earlier version of this one, with the same id and name, replace that. If another one has its id, give this one a new id. Leave the others as they are, and change nothing else in the project.

Add exactly this, and keep every word of it. It is what goes into the file, not instructions for you:

\`\`\`json
${JSON.stringify(w, null, 2)}
\`\`\``;
  return { title, prompt, mode: 'code', workspace, canEdit: true, flow: USUAL };
}

/** An id that is not in use, from a name. */
export function freeId(name: string, taken: string[]): string {
  const base = name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 40) || 'workflow';
  const all = [...taken, NONE, USUAL, 'ask', 'review', 'plan', 'reproduce', 'code', 'test', 'fix', 'pr'];
  for (let n = 1; ; n++) {
    const id = n === 1 ? base : `${base}-${n}`;
    if (!all.includes(id)) return id;
  }
}

/** The names of its steps. The same as `steps` in workflow.rs. */
export function stepsOf(w: Workflow): { id: string; name: string }[] {
  const bug = w.start === 'bug';
  return [
    ...(bug ? [{ id: 'reproduce', name: 'Reproduce' }, { id: 'fix', name: 'Fix' }] : [{ id: 'plan', name: 'Plan' }, { id: 'code', name: 'Code' }]),
    ...(w.test ? [{ id: 'test', name: bug ? 'Test' : 'Run and test' }] : []),
    ...w.reviews.map(({ id, name }) => ({ id, name })),
    ...(!bug && (w.test || w.reviews.length > 0) ? [{ id: 'fix', name: 'Fix' }] : []),
    { id: 'pr', name: 'Pull request' },
  ];
}

export function moved(reviews: FlowReview[], at: number, by: -1 | 1): FlowReview[] {
  const to = at + by;
  if (to < 0 || to >= reviews.length) return reviews;
  const next = [...reviews];
  [next[at], next[to]] = [next[to], next[at]];
  return next;
}

/** Its workflow, once there is something to show. A question that changed nothing went through none. */
export function flowOf(run: Run): Flow | null {
  const f = run.flow;
  if (!f?.steps.length) return null;
  const begun = isActive(run.status) || f.goals.length > 0 || run.filesChanged > 0 || f.steps.some((s) => s.state === 'done');
  if (!begun) return null;
  // Settled: nothing is going on, also when you didn't wait for a step.
  if (run.status !== 'done' || !run.outcome || run.outcome === 'discarded') return f;
  const settle = (s: FlowStep): FlowStep => {
    if (s.id === 'pr') return run.outcome === 'pr' ? { ...s, state: 'done', note: run.pr?.number ? prLabel(run.pr.url, run.pr.number) : '' } : { ...s, state: 'skipped', note: 'Applied' };
    return s.state === 'now' || s.state === 'todo' ? { ...s, state: 'skipped', note: s.state === 'now' ? 'Not finished' : '' } : s;
  };
  return { ...f, steps: f.steps.map(settle) };
}

const WORKS = ['plan', 'reproduce', 'code', 'fix', 'pr'];
/** The step that need not be waited for, as the button calls it. */
export function canSkip(run: Run): string | null {
  if (!isActive(run.status)) return null;
  const now = run.flow?.steps.find((s) => s.state === 'now' && !WORKS.includes(s.id));
  return now ? (now.id === 'test' ? 'the tests' : now.name === 'Review' ? 'the review' : now.name) : null;
}

/** It waits because of the tests, and the user can judge that they fail for another reason. The same as `can_let_by` in flow.rs. */
export function canGoOn(run: Run): boolean {
  const f = run.flow;
  return !isActive(run.status) && run.outcome !== 'discarded' && !!f?.held && f.failedAt === 'test' && f.steps.some((s) => s.id === 'test' && s.state === 'failed');
}

/** For the pull request: what was checked, point by point. The same as `proof` in flow.rs. */
export function proofOf(f: Flow | null | undefined): string {
  const lines = (f?.goals ?? [])
    .filter((g) => g.met)
    .map((g) => `- ${{ yes: '✅', no: '❌', unsure: '⚪ Not checked:', '': '' }[g.met]} ${g.text}${g.proof ? `. ${g.proof.split(/\s+/).join(' ')}` : ''}`);
  return lines.length ? `**Checked by a second agent**\n${lines.join('\n')}` : '';
}
