import { expect, test } from 'bun:test';
import { canSkip, flowOf, freeId, moved, NONE, proofOf, stepsOf, TOTAS, usualOf, withoutWorkflow, withWorkflow, workflowsOf } from '../src/lib/flow';
import { checksIn } from '../src/lib/checks';
import type { Config, Flow, FlowStep, Message, Run, Workflow } from '../src/lib/types';

const step = (id: FlowStep['id'], state: FlowStep['state']): FlowStep => ({ id, name: id, state });
const flow = (steps: FlowStep[], more: Partial<Flow> = {}): Flow => ({ kind: 'feature', steps, goals: [], round: 0, held: '', ...more });
const run = (r: Partial<Run>) => ({ status: 'running', filesChanged: 0, ...r }) as Run;

test('only the tests and the review can be skipped, and only while they are on', () => {
  expect(canSkip(run({ flow: flow([step('code', 'now')]) }))).toBeNull();
  expect(canSkip(run({ flow: flow([step('test', 'now')]) }))).toBe('the tests');
  expect(canSkip(run({ flow: flow([step('test', 'done'), { ...step('review', 'now'), name: 'Review' }]) }))).toBe('the review');
  expect(canSkip(run({ status: 'stopped', flow: flow([step('review', 'now')]) }))).toBeNull();
  expect(canSkip(run({}))).toBeNull();
  expect(canSkip(run({ flow: flow([{ id: 'security', name: 'Security', state: 'now' }]) }))).toBe('Security');
});

test('a task that only answered shows no steps', () => {
  const f = flow([step('plan', 'now'), step('pr', 'todo')]);
  expect(flowOf(run({ status: 'done', flow: f }))).toBeNull();
  expect(flowOf(run({ flow: f }))).toBe(f);
  expect(flowOf(run({ status: 'review', filesChanged: 1, flow: f }))).toBe(f);
});

test('once it is settled, no step is left open', () => {
  const f = flow([step('code', 'done'), step('review', 'now'), step('fix', 'todo'), step('pr', 'todo')]);
  const states = (r: Partial<Run>) => flowOf(run({ filesChanged: 1, flow: f, ...r }))!.steps.map((s) => s.state);
  expect(states({ status: 'done', outcome: 'pr' })).toEqual(['done', 'skipped', 'skipped', 'done']);
  expect(states({ status: 'done', outcome: 'applied' })).toEqual(['done', 'skipped', 'skipped', 'skipped']);
  const note = (url: string, number: number) => flowOf(run({ status: 'done', outcome: 'pr', pr: { url, number } as Run['pr'], flow: f }))!.steps[3].note;
  expect(note('https://github.com/a/b/pull/95', 95)).toBe('PR #95');
  expect(note('https://gitlab.com/a/b/-/merge_requests/7', 7)).toBe('MR !7');
  // Nobody said yet which number it has.
  expect(note('https://github.com/a/b/pull/95', 0)).toBe('');
  // It works on it again, or it is still to be decided.
  expect(states({ outcome: 'pr' })).toEqual(['done', 'now', 'todo', 'todo']);
  expect(states({ status: 'review', outcome: 'pr' })).toEqual(['done', 'now', 'todo', 'todo']);
  expect(states({ status: 'error' })).toEqual(['done', 'now', 'todo', 'todo']);
});

test('the pull request says what was proven and what was not', () => {
  const goals: Flow['goals'] = [{ text: 'A', met: 'yes', proof: 'ran\nit' }, { text: 'B', met: 'unsure', proof: '' }, { text: 'C', met: '', proof: '' }];
  expect(proofOf(flow([], { goals }))).toBe('**Checked by a second agent**\n- ✅ A. ran it\n- ⚪ Not checked: B');
  expect(proofOf(undefined)).toBe('');
});

test("the project's check counts, whatever it is called", () => {
  const m = (tool: string, text: string, ok: boolean) => ({ id: text, tool, text, ok }) as Message;
  expect(checksIn([m('check', 'just all', true), m('bash', 'ls', true)]).map((c) => c.command)).toEqual(['just all']);
});

// The words are in two languages, so they are compared.
test('the steps and marks are the same in the app and the engine', async () => {
  const rust = await Bun.file(new URL('../src-tauri/src/flow.rs', import.meta.url)).text();
  const steps = await Bun.file(new URL('../src-tauri/src/workflow.rs', import.meta.url)).text();
  for (const w of TOTAS) for (const s of stepsOf(w)) if (s.id !== 'review') expect(steps).toContain(s.id === 'test' ? `"${s.name}"` : `("${s.id}", "${s.name}")`);
  for (const w of ['✅', '❌', '⚪ Not checked:', '**Checked by a second agent**']) expect(rust).toContain(w);
});

const mine: Workflow = { ...TOTAS[0], id: 'mine', name: 'Mine', reviews: [] };

test('workflows are Tota’s with your changes, then yours', () => {
  const names = (workflows?: Workflow[]) => workflowsOf({ workflows }).map((w) => w.name);
  expect(names()).toEqual(['Feature', 'Bug fix']);
  const own = withWorkflow({ workflows: withWorkflow({}, mine) }, { ...TOTAS[1], name: 'Bug', rounds: 1 });
  expect(names(own)).toEqual(['Feature', 'Bug', 'Mine']);
  expect(names(withWorkflow({ workflows: own }, { ...mine, name: 'New' }))).toEqual(['Feature', 'Bug', 'New']);
  expect(names(withoutWorkflow({ workflows: own }, 'bug'))).toEqual(['Feature', 'Bug fix', 'Mine']);
});

test('a project starts with its own workflow, and one that is gone is no reason to skip the review', () => {
  const c = (workflow: string) => ({ workflows: [mine], workspaces: { '/p': { setupCommand: '', workflow } } }) as unknown as Config;
  expect(['', 'mine', 'gone', NONE].map((w) => usualOf(c(w), '/p'))).toEqual(['feature', 'mine', 'feature', NONE]);
  expect(usualOf(undefined, undefined)).toBe('feature');
});

test('steps follow from what is in it, and reviews can change places', () => {
  expect(stepsOf(mine).map((s) => s.id)).toEqual(['plan', 'code', 'test', 'fix', 'pr']);
  expect(stepsOf({ ...mine, test: false }).map((s) => s.id)).toEqual(['plan', 'code', 'pr']);
  const [a, b] = ['a', 'b'].map((id) => ({ id, name: id, notes: '', model: '' }));
  expect([moved([a, b], 1, -1), moved([a, b], 1, 1)]).toEqual([[b, a], [a, b]]);
});

test('an id is new, and never one that means something else', () => {
  expect([freeId('My workflow!', []), freeId('My workflow', ['my-workflow']), freeId('None', []), freeId('日本', [])]).toEqual(['my-workflow', 'my-workflow-2', 'none-2', 'workflow']);
});
