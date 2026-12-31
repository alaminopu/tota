import { expect, test } from 'bun:test';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { clock, Film } from '../src/components/Shot';
import { Tools } from '../src/components/RunView';
import type { Message } from '../src/lib/types';

const look = (id: string, more: Partial<Message> = {}): Message => ({ id, role: 'tool', text: `Step ${id}`, at: 0, tool: 'look', ok: true, ...more });
const button = (html: string, id: string) => html.match(new RegExp(`<button[^>]*aria-label="[^"]*: Step ${id}".*?</button>`))![0];

test('a video shows with the pictures and says that it is one', () => {
  const html = renderToStaticMarkup(<Tools run="r" live={false} tools={[look('a'), look('b', { video: true }), look('c', { ok: false, video: true })]} />);
  expect(button(html, 'a')).toContain('Enlarge: Step a');
  expect(button(html, 'a')).not.toContain('film');
  expect(button(html, 'b')).toContain('Open video: Step b');
  expect(button(html, 'b')).toContain('film-mark');
  // One that failed has nothing to show.
  expect(html.match(/<figure/g)).toHaveLength(2);
});

test('a video waits for you, and every control has a name', () => {
  const html = renderToStaticMarkup(<Film run="r" m={look('b', { video: true })} poster="data:image/png;base64,AA" />);
  expect(html).not.toMatch(/autoplay/i);
  expect(html).toContain('poster="data:image/png;base64,AA"');
  for (const name of ['Play', 'Position', 'Step b']) expect(html).toContain(`aria-label="${name}"`);
  expect(html).toContain('aria-valuetext="0:00 of 0:00"');
  expect([0, 4.6, 59.99, 61].map(clock)).toEqual(['0:00', '0:04', '0:59', '1:01']);
});

test('the window may play what the agent recorded, and nothing from elsewhere', async () => {
  const { app } = await Bun.file(new URL('../src-tauri/tauri.conf.json', import.meta.url)).json();
  expect(app.security.csp).toContain("media-src 'self' data:;");
});
