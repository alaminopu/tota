import { expect, test } from 'bun:test';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import Composer from '../src/components/Composer';
import Parts, { PartsCard } from '../src/components/Parts';
import { InQueue } from '../src/components/Queue';
import { StatusTag } from '../src/components/marks';
import { ModeIcon } from '../src/components/ui';
import { kindOf } from '../src/lib/format';
import { isTicked, partsIn, stateOf, tick, type Ticks } from '../src/lib/parts';
import type { Message, Part, Run } from '../src/lib/types';
import type { Tota } from '../src/lib/useTota';

const part = (id: string, needs: string[] = [], more: Partial<Part> = {}): Part => ({ id, title: `Part ${id}`, text: `Text of ${id}`, doneWhen: [`${id} works`], flow: 'feature', needs, ...more });
const run = (r: Partial<Run>) => ({ id: 'r', title: 'Task', mode: 'code', status: 'done', gates: [], workspace: '/a/shop', ...r }) as Run;
const made = (id: string, needs: string[], r: Partial<Run>) => run({ id: `run-${id}`, title: `Part ${id}`, parent: 'r', part: { id, needs }, ...r });
const tota = (runs: Run[] = []) => ({ runs, config: { recentWorkspaces: ['/a/shop'], workspaces: {}, workflows: [] }, workspace: { path: '/a/shop', name: 'shop', exists: true, isGit: true } }) as unknown as Tota;
const none = () => {};
const list = (parts: Part[], runs: Run[] = [], ticks: Ticks = {}) => renderToStaticMarkup(<Parts run={run({ mode: 'ask', research: true, parts })} tota={tota(runs)} ticks={ticks} setTicks={none} onOpen={none} />);
const rows = (html: string) => html.split('<li class="part"').slice(1);

test('a tick brings along what the part needs, and taking it away what needs the part', () => {
  const parts = [part('a'), part('b', ['a']), part('c', ['b']), part('d')];
  const on = (t: Ticks) => parts.filter((p) => isTicked(t, p)).map((p) => p.id);
  expect(on({})).toEqual(['a', 'b', 'c', 'd']);
  const off = tick(parts, {}, 'a', false);
  expect(on(off)).toEqual(['d']);
  expect(on(tick(parts, off, 'b', true))).toEqual(['a', 'b', 'd']);
  expect(on(tick(parts, off, 'c', true))).toEqual(['a', 'b', 'c', 'd']);
  // One whose task was deleted is not started again by accident.
  const gone = [part('a', [], { run: 'gone' }), part('b', ['a'])];
  expect(gone.filter((p) => isTicked({}, p)).map((p) => p.id)).toEqual(['b']);
  expect(isTicked(tick(gone, { b: false }, 'b', true), gone[0])).toBe(false);
});

test('the parts show what they are and need, with the details folded in', () => {
  const html = list([part('a', [], { flow: 'bug' }), part('b', ['a'], { flow: 'quick' })], [], { b: false });
  const [a, b] = rows(html);
  for (const has of ['Part a', 'Bug fix', 'Start Part a', 'checked=""', 'More for Part a', 'Show the details of Part a']) expect(a).toContain(has);
  expect(a).not.toContain('Needs');
  for (const has of ['Quick change', 'Needs 1', 'Needs “Part a”']) expect(b).toContain(has);
  expect(b).not.toContain('checked=""');
  expect(html).not.toContain('Text of');
  expect(html).toContain('Start 1 task');
  expect(list([part('a')], [], { a: false })).toMatch(/btn primary" disabled=""/);
});

test('after the start each part says what became of it', () => {
  const parts = ['a', 'b', 'c', 'd', 'e', 'f'].map((id) => part(id, id === 'b' ? ['a'] : id === 'd' ? ['c'] : [], { run: `run-${id}` }));
  const runs = [
    made('a', [], { status: 'error', seen: true }),
    made('b', ['a'], { status: 'queued', line: 1, lineWhy: '“Part a” failed, so this does not start by itself' }),
    made('c', [], { status: 'running' }),
    made('d', ['c'], { status: 'queued', line: 2, lineWhy: 'Waits until “Part c” is done' }),
    made('e', [], { status: 'review' }),
    made('f', [], { outcome: 'pr' }),
  ];
  const html = list(parts, runs);
  const said = rows(html);
  for (const [i, state] of ['Failed', 'Waiting', 'Working', 'Waiting', 'Needs you', 'Done'].entries()) expect(said[i]).toContain(`>${state}</span>`);
  expect(said[1]).toContain('part-why stuck');
  expect(said[1]).toContain('does not start by itself');
  expect(said[3]).toContain('Waits until');
  expect(said[3]).not.toContain('stuck');
  // Nothing is left to tick, change or start.
  for (const not of ['checkbox', 'More for', 'btn primary']) expect(html).not.toContain(not);
  expect(html.match(/Open its task/g)).toHaveLength(6);
  expect(stateOf(run({ outcome: 'discarded' }))).toBe('Discarded');
  expect(stateOf(run({ status: 'waiting' }))).toBe('Needs you');

  const card = (r: Run[]) => renderToStaticMarkup(<PartsCard run={run({ parts })} runs={r} onOpen={none} />);
  expect(card(runs)).toContain('1 of 6 parts done');
  expect(card([])).toContain('6 parts to start');
  // One that failed and then went on is not listed twice, and one of another task with the same id not at all.
  expect(list([part('a')], [made('a', [], { parent: 'other' })])).toContain('Start 1 task');
  // Behind others in the queue, a part still says what it needs.
  expect(renderToStaticMarkup(<InQueue tota={tota(runs)} run={runs[3]} />)).toContain('Number 2 in the queue. Waits until');
});

test('research has its own icon and no choice of what it may do', () => {
  const box = (kind: string, r: Run | null = null) => renderToStaticMarkup(<Composer tota={tota()} run={r} drafts={{ texts: {}, pictures: {}, options: { kind, withLocal: null }, access: { '/a/shop:ask': 'edit', r: 'edit' }, sending: {}, locks: new Set() } as never} onStarted={none} />);
  const html = box('ask:research');
  expect(html).toContain('What it is: Research');
  expect(html).toContain('lucide-telescope');
  expect(html).not.toContain('What the task may do');
  expect(html).not.toContain('new branch');
  expect(box('ask')).toContain('What the task may do');
  // Nor later on.
  expect(box('ask', run({ mode: 'ask', research: true }))).not.toContain('What the task may do');
  expect(box('ask', run({ mode: 'ask' }))).toContain('What the task may do');
  expect(renderToStaticMarkup(<ModeIcon mode={kindOf({ mode: 'ask', research: true })} />)).toContain('Research');
  expect(kindOf({ mode: 'ask' })).toBe('ask');
  expect(renderToStaticMarkup(<StatusTag run={run({ mode: 'ask', research: true })} />)).toContain('Done');
});

test('the list is where it was handed in last', () => {
  const m = (id: string, ok?: boolean, tool = 'submit_parts') => ({ id, role: 'tool', tool, text: '', ok, at: 1 }) as Message;
  expect(partsIn([m('1', true), m('2', true), m('3', false), m('4'), m('5', true, 'show_page')])?.id).toBe('2');
});
