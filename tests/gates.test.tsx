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
