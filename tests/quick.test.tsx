import { expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { keysOn } from '../src/components/SettingsView';

test('a shortcut is written the way each system writes it', () => {
  expect(keysOn('macos', 'Ctrl+Alt+T')).toBe('⌃⌥T');
  expect(keysOn('windows', 'Ctrl+Alt+T')).toBe('Ctrl+Alt+T');
  expect(keysOn('linux', 'Ctrl+Alt+N')).toBe('Ctrl+Alt+N');
});

// A window that is missing here opens, and then nothing in it works.
test('every window the app opens may talk to it', () => {
  const read = (p: string) => readFileSync(new URL(`../src-tauri/${p}`, import.meta.url), 'utf8');
  const made = [...read('src/tray.rs').matchAll(/WebviewWindowBuilder::new\(&app, "(\w+)"/g)].map((m) => m[1]);
  expect(made).toEqual(['quick']);
  expect(JSON.parse(read('capabilities/default.json')).windows).toEqual(['main', ...made]);
});
