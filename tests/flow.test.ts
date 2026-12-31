import { expect, test } from 'bun:test';
import { canSkip, flowOf, proofOf } from '../src/lib/flow';
import { checksIn } from '../src/lib/checks';
import type { Flow, FlowStep, Message, Run } from '../src/lib/types';

const step = (id: FlowStep['id'], state: FlowStep['state']): FlowStep => ({ id, name: id, state });
const flow = (steps: FlowStep[], more: Partial<Flow> = {}): Flow => ({ kind: 'feature', steps, goals: [], round: 0, held: '', ...more });
const run = (r: Partial<Run>) => ({ status: 'running', filesChanged: 0, ...r }) as Run;

test('only the tests and the review can be skipped, and only while they are on', () => {
  expect(canSkip(run({ flow: flow([step('code', 'now')]) }))).toBeNull();
  expect(canSkip(run({ flow: flow([step('test', 'now')]) }))).toBe('the tests');
  expect(canSkip(run({ flow: flow([step('test', 'done'), step('review', 'now')]) }))).toBe('the review');
  expect(canSkip(run({ status: 'stopped', flow: flow([step('review', 'now')]) }))).toBeNull();
  expect(canSkip(run({}))).toBeNull();
});

test('a task that only answered shows no steps', () => {
  const f = flow([step('plan', 'now'), step('pr', 'todo')]);
  expect(flowOf(run({ status: 'done', flow: f }))).toBeNull();
  expect(flowOf(run({ flow: f }))).toBe(f);
  expect(flowOf(run({ status: 'review', filesChanged: 1, flow: f }))).toBe(f);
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
  for (const id of ['plan', 'reproduce', 'code', 'test', 'review', 'fix', 'pr']) expect(rust).toContain(`("${id}", `);
  for (const w of ['✅', '❌', '⚪ Not checked:', '**Checked by a second agent**']) expect(rust).toContain(w);
});
