import { expect, test } from 'bun:test';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import GateCard from '../src/components/GateCard';
import type { Run } from '../src/lib/types';
import type { Tota } from '../src/lib/useTota';

const card = (payload: object, kind = 'pr') =>
  renderToStaticMarkup(<GateCard run={{ id: 'r', baseBranch: 'side', mode: 'code' } as Run} gate={{ id: 'g', kind, payload } as Run['gates'][0]} tota={{ integrations: [] } as unknown as Tota} />);
const all = { title: 'Add it', body: 'Why', base: 'main', commits: [], files: 2, additions: 3, deletions: 1, warnings: [], draft: true };

test('a pull request shows all that goes out before it does', () => {
  const plain = card(all);
  for (const has of ['Add it', 'Why', 'main', '2 changed files', 'Open draft']) expect(plain).toContain(has);
  expect(plain).not.toContain('Also includes');
  const more = card({ ...all, commits: ['my own', 'another'], warnings: ['May contain credentials: .env'], uncommitted: true });
  for (const has of ['2 earlier commits', 'from side', 'my own', 'another', '.env', 'uncommitted edits']) expect(more).toContain(has);
  const update = card({ ...all, update: 'https://github.com/a/b/pull/1' });
  expect(update).toContain('Push update');
  expect(update).not.toContain('Into');
});

test('a thread shows where it goes and what it is told', () => {
  const start = card({ op: 'start', project: 'api', elsewhere: true, title: 'Look', mode: 'ask', message: 'Find it', auto: true, kinds: ['x'] }, 'thread');
  for (const has of ['Start a thread in api?', 'Look', 'Find it', 'Only reads', 'Don’t ask again']) expect(start).toContain(has);
  // With text from others in it, there is no way to allow it for good.
  const send = card({ op: 'send', project: 'api', title: 'Look', mode: 'code', message: 'Find it', auto: false, kinds: [] }, 'thread');
  expect(send).toContain('Send this to “Look”?');
  for (const not of ['ask again', 'Allow']) expect(send).not.toContain(not);
});

test('a change to Tota shows what was and what it becomes, and can never be allowed for good', () => {
  const c = { area: 'settings', op: '', title: '', text: '', was: '', kinds: [], rows: [{ at: 'shop', name: 'Code tasks start with', from: 'Edit', to: 'Autopilot' }] };
  const settings = card(c, 'setting');
  for (const has of ['Change this?', 'Code tasks start with', 'shop', 'Edit', 'Autopilot']) expect(settings).toContain(has);
  const routine = card({ ...c, area: 'routine', op: 'add', title: 'Morning', text: 'Check the builds', rows: [{ at: '', name: 'Starts', from: '', to: 'Every day at 09:00' }] }, 'setting');
  for (const has of ['Add this routine?', 'Morning', 'Every day at 09:00', 'Check the builds']) expect(routine).toContain(has);
  const rule = card({ ...c, area: 'rule', op: 'edit', text: 'New words', was: 'Old words', rows: [] }, 'setting');
  for (const has of ['Change this rule?', 'New words', 'Old words']) expect(rule).toContain(has);
  for (const one of [settings, routine, rule]) for (const not of ['ask again', 'Allow']) expect(one).not.toContain(not);
});

test('projects, tasks and connections are asked about by what happens to them', () => {
  const c = { title: '', text: '', was: '', kinds: [], rows: [{ at: 'shop', name: 'Fix the cart', from: '', to: 'Deleted, with its changes' }] };
  const gone = card({ ...c, area: 'task', op: 'delete' }, 'setting');
  for (const has of ['Delete this task for good?', 'Fix the cart', 'with its changes', 'btn danger']) expect(gone).toContain(has);
  const out = card({ ...c, area: 'task', op: 'unqueue' }, 'setting');
  for (const has of ['out of the queue and delete it?', 'btn danger']) expect(out).toContain(has);
  const added = card({ ...c, area: 'task', op: 'add', title: 'shop', text: 'All it says', rows: [...c.rows, ...c.rows] }, 'setting');
  for (const has of ['Add these 2 tasks to the queue?', 'All it says']) expect(added).toContain(has);
  expect(card({ ...c, area: 'project', op: 'remove', title: 'shop' }, 'setting')).toContain('Take this project off the list?');
  const service = card({ ...c, area: 'connection', op: 'add', title: 'Linear', rows: [{ at: '', name: 'Address', from: '', to: 'https://mcp.linear.app/mcp' }] }, 'setting');
  for (const has of ['Add this connection?', 'Linear', 'https://mcp.linear.app/mcp']) expect(service).toContain(has);
  for (const one of [gone, added, service]) expect(one).not.toContain('ask again');
});
