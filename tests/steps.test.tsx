import { expect, test } from 'bun:test';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import type { Message, Run } from '../src/lib/types';

const look = (n: number) => ({ id: `p${n}`, role: 'tool', tool: 'look', text: `Picture ${n}`, ok: true, at: n }) as Message;

test('what a task does right now is the last thing shown, however many pictures it took', async () => {
  const { Tools } = await import('../src/components/RunView');
  const now = { id: 'now', role: 'tool', tool: 'bash', text: 'cargo test', at: 99 } as Message;
  for (const count of [1, 3, 4, 17]) {
    const html = renderToStaticMarkup(<Tools run="r" live tools={[...Array.from({ length: count }, (_, i) => look(i + 1)), now]} />);
    expect(html.lastIndexOf('cargo test')).toBeGreaterThan(html.lastIndexOf('<figure'));
    // The newest ones, and a way to the others.
    expect(html.split('<figure').length - 1).toBe(Math.min(count, 3));
    expect(html).toContain(`Picture ${count}`);
    expect(html.includes(`Show all ${count} pictures`)).toBe(count > 3);
  }
});

test('a search that finds nothing is not shown as something that went wrong', async () => {
  const { saysNo } = await import('../src/lib/steps');
  const ran = (text: string, code = 1, output = '') => ({ id: text, role: 'tool', tool: 'bash', text, ok: false, output: `${output}\n\nCommand exited with code ${code}`, at: 1 }) as Message;
  for (const c of ['grep -rn "a|b" src', "cat a | grep -v 'x; y'", 'ls; rg todo', 'sed -n 1,9p a\ngrep -n b a', 'git grep todo', 'grep -rn errexit scripts', 'ls; grep -rn pipefail src', 'diff a b', "cat > a <<'E'\nx\nE\ngrep y a", '[ -f a ]', 'grep a \\\n b']) expect([c, saysNo(ran(c))]).toEqual([c, true]);
  // What failed still says so, also when the word is only somewhere in it.
  for (const c of ['cargo test', 'grep a b; cargo test', 'cargo test && grep a b', 'set -o pipefail; cargo test | grep ok', 'set -e; cargo test; grep a b', 'set -o errexit; cargo test; grep a b', 'set -u -e\ncargo test\ngrep a b', 'set -eu; cargo test; grep a b', 'set -euo pipefail\ncargo test\ngrep a b', 'bash -o pipefail x; grep a b', 'echo "; grep x"; false', 'testing', "node -e 'x' # a"]) expect([c, saysNo(ran(c))]).toEqual([c, false]);
  expect(saysNo(ran('grep a b', 2))).toBe(false);
  expect(saysNo({ ...ran('grep a b'), ok: true })).toBe(false);

  const { Tools } = await import('../src/components/RunView');
  const html = (t: Message) => renderToStaticMarkup(<Tools run="r" live={false} tools={[t]} />);
  expect(html(ran('grep a b'))).toContain('answered no');
  expect(html(ran('grep a b'))).not.toContain('bad');
  expect(html(ran('cargo test'))).toContain('tool-dot bad');
});

test('a task that is scrolled down still says what it is, where it is and how to stop it', async () => {
  const { Pinned } = await import('../src/components/RunView');
  const step = (id: string, state: string) => ({ id, name: id, state, note: '' });
  const run = (status: string) => ({ id: 'r', title: 'Save a cart', status, flow: { goals: [], steps: [step('Code', 'done'), step('Review', 'now')] } }) as unknown as Run;
  const html = (status: string, past = true) => renderToStaticMarkup(<Pinned run={run(status)} past={past} onStop={() => {}} />);
  expect(html('running')).toContain('Save a cart');
  expect(html('running')).toContain('aria-label="Code: done, Review: in progress"');
  expect(html('running')).toContain('Stop');
  expect(html('done')).not.toContain('Stop');
  // Never twice: the page's own top is still there.
  expect(html('running', false)).not.toContain('Save a cart');
});
