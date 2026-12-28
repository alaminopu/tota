import { expect, test } from 'bun:test';
import { needsYou } from '../src/lib/format';
import { awaited, family, nested, settled, shelves } from '../src/lib/tasks';
import type { Run } from '../src/lib/types';

const run = (id: string, status: string, archived = false) => ({ id, status, archived }) as Run;

test('tasks are sorted by how they ended, and archived ones are out of the way', () => {
  const s = shelves([run('a', 'running'), run('b', 'review'), run('c', 'done'), run('d', 'error'), run('e', 'stopped'), run('f', 'done', true), run('g', 'error', true)]);
  expect(Object.fromEntries(Object.entries(s).map(([k, v]) => [k, v.map((r) => r.id).join('')]))).toEqual({ all: 'abcde', open: 'ab', done: 'c', failed: 'd', stopped: 'e', archived: 'fg' });
  expect([needsYou(run('d', 'error')), needsYou(run('g', 'error', true)), needsYou(run('b', 'review', true))]).toEqual([true, false, false]);
});

test('only tasks with nothing left to decide are swept up', () => {
  const ready = { proposals: [{ state: 'ready' }] };
  const all = [run('a', 'waiting'), run('b', 'review'), run('c', 'done'), run('d', 'error'), run('e', 'stopped'), { ...run('f', 'done'), ...ready }, { ...run('g', 'error'), ...ready }] as Run[];
  expect(all.filter(settled).map((r) => r.id).join('')).toBe('cde');
});

test('threads are listed under the task that started them, each once', () => {
  const kid = (id: string, parent: string, reportTo: string[] = []) => ({ ...run(id, 'running'), parent, reportTo, createdAt: Number(id.slice(1)) }) as Run;
  const all = [kid('k1', 'a', ['a']), run('b', 'running'), kid('k2', 'k1'), run('a', 'running'), kid('k3', 'gone'), kid('k4', 'a')];
  expect(nested(all).map((n) => `${n.run.id}${n.depth}`)).toEqual(['b0', 'a0', 'k11', 'k22', 'k41', 'k30']);
  // Even a list that goes round in a circle ends.
  expect(nested([kid('k1', 'k2'), kid('k2', 'k1')]).length).toBe(0);
  expect(awaited(all, 'a').map((r) => r.id)).toEqual(['k1']);
  // The same tree, whichever of them is open.
  const tasks = all.map((r) => ({ ...r, createdAt: r.createdAt ?? 0 }));
  for (const id of ['a', 'k1', 'k2', 'k4']) expect(family(tasks, id).map((n) => `${n.run.id}${n.depth}`)).toEqual(['a0', 'k11', 'k22', 'k41']);
  expect(family(tasks, 'b').length).toBe(1);
});
