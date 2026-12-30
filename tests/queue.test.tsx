import { expect, test } from 'bun:test';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import Queue, { InQueue } from '../src/components/Queue';
import { statusText } from '../src/lib/format';
import { inLine, moved, queueOf } from '../src/lib/queue';
import type { Run } from '../src/lib/types';
import type { Tota } from '../src/lib/useTota';

const run = (id: string, line: number | null, more: Partial<Run> = {}) => ({ id, title: id, mode: 'code', status: 'queued', workspace: '/a', line, gates: [], ...more }) as Run;

test('each project has its own order, and only what has not started is in it', () => {
  const runs = [run('c', 9), run('a', 2), run('x', 1, { workspace: '/b' }), run('slot', null), run('went', 1, { status: 'running' }), run('b', 5)];
  expect(queueOf(runs, '/a').map((r) => r.id)).toEqual(['a', 'b', 'c']);
  expect(runs.filter(inLine).length).toBe(4);
  expect(statusText(run('a', 1))).toBe('In the queue');
  expect(statusText(run('a', null))).toBe('Queued');
});

test('one moves, the others keep their order', () => {
  expect(moved(['a', 'b', 'c'], 'a', 2)).toEqual(['b', 'c', 'a']);
  expect(moved(['a', 'b', 'c'], 'c', 0)).toEqual(['c', 'a', 'b']);
  expect(moved(['a', 'b', 'c'], 'b', 1)).toEqual(['a', 'b', 'c']);
});

test('only the next one says what it waits for', () => {
  const runs = [run('b', 2, { lineWhy: 'old news' }), run('a', 1, { lineWhy: 'Starts after “x”' })];
  const tota = { runs } as Tota;
  const html = renderToStaticMarkup(<Queue tota={tota} runs={runs} onOpen={() => {}} />);
  expect(html.indexOf('Starts after')).toBeGreaterThan(html.indexOf('Start a now') - 2000);
  expect(html).not.toContain('old news');
  expect(html.match(/<li/g)?.length).toBe(2);
  expect(renderToStaticMarkup(<InQueue tota={tota} run={runs[0]} />)).toContain('Number 2 in the queue');
  expect(renderToStaticMarkup(<InQueue tota={tota} run={runs[1]} />)).toContain('Starts after');
});
