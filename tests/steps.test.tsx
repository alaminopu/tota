import { expect, test } from 'bun:test';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import type { Message } from '../src/lib/types';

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
