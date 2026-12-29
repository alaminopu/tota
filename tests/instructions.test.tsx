import { expect, test } from 'bun:test';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import type { WorkLevels } from '../src/lib/types';

globalThis.localStorage ??= { getItem: () => null, setItem: () => {} } as unknown as Storage;
const { Levels, ROWS } = await import('../src/components/Automation');

const desk: WorkLevels = { reviews: 'prepare', mentions: 'prepare', errors: 'do', ownPrs: 'off', issues: 'prepare' };

test('every kind of work can be given instructions', () => {
  const html = renderToStaticMarkup(<Levels desk={desk} set={() => {}} notes={{ errors: 'Group them' }} onNotes={() => {}} />);
  for (const r of ROWS) expect(html).toContain(`Instructions for ${r.title}`);
  expect(html.match(/note-btn on/g)?.length).toBe(1);
  expect(html).toContain('Your instructions: Group them');
  // On the first screen there is only the choice.
  expect(renderToStaticMarkup(<Levels desk={desk} set={() => {}} />)).not.toContain('note-btn');
});

test('the names match what Rust looks up', async () => {
  const rust = await Bun.file(new URL('../src-tauri/src/desk.rs', import.meta.url)).text();
  const names = rust.match(/fn kind_of[\s\S]*?\n}/)![0].match(/=> "(\w+)"/g)!.map((m) => m.slice(4, -1));
  expect([...new Set(names)].sort()).toEqual(ROWS.map((r) => r.kind as string).sort());
});
