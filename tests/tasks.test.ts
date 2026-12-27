import { expect, test } from 'bun:test';
import { needsYou } from '../src/lib/format';
import { settled, shelves } from '../src/lib/tasks';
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
