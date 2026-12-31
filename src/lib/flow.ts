import type { Config, Flow, FlowReview, FlowStep, Run, Workflow } from './types';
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

/** Tota's own with what you changed, and then yours. The same as `all` in workflow.rs. */
export function workflowsOf(c: Has | null | undefined): Workflow[] {
  const saved = c?.workflows ?? [];
  return [...TOTAS.map((t) => saved.find((w) => w.id === t.id) ?? t), ...saved.filter((w) => !TOTAS.some((t) => t.id === w.id))];
}

/** What a new Code task in this project goes through: a workflow's id, or `none`. */
export function usualOf(c: Pick<Config, 'workflows' | 'workspaces'> | null | undefined, path: string | undefined): string {
  const own = (path && c?.workspaces[path]?.workflow) || TOTAS[0].id;
  return own === NONE || workflowsOf(c).some((w) => w.id === own) ? own : TOTAS[0].id;
}

export const withWorkflow = (c: Has, w: Workflow): Workflow[] => {
  const saved = c.workflows ?? [];
  return saved.some((x) => x.id === w.id) ? saved.map((x) => (x.id === w.id ? w : x)) : [...saved, w];
};
/** Yours is gone, and one of Tota's is as it was. */
export const withoutWorkflow = (c: Has, id: string): Workflow[] => (c.workflows ?? []).filter((w) => w.id !== id);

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
