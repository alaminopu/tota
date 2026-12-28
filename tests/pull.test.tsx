import { expect, test } from 'bun:test';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import GateCard from '../src/components/GateCard';
import type { Run } from '../src/lib/types';
import type { Tota } from '../src/lib/useTota';

const card = (payload: object) =>
  renderToStaticMarkup(<GateCard run={{ id: 'r', baseBranch: 'side', mode: 'code' } as Run} gate={{ id: 'g', kind: 'pr', payload } as Run['gates'][0]} tota={{ integrations: [] } as unknown as Tota} />);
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
