import { expect, test } from 'bun:test';
import { moveFor, stay, step } from '../src/lib/review';

const key = (key: string, more = {}) => ({ key, metaKey: false, ctrlKey: false, altKey: false, repeat: false, ...more });

test('nothing can be answered before something is picked', () => {
  for (const k of 'abcdefghiklmnopqrstuvwxyz0123456789') expect(moveFor(key(k), false)).toBeNull();
  for (const k of ['Enter', ' ', 'Escape', 'Tab']) expect(moveFor(key(k), false)).toBeNull();
  expect(moveFor(key('j'), false)).toBe('next');
});

test('a held key or a shortcut answers nothing', () => {
  for (const k of ['a', 'd', '1', 'o']) {
    expect(moveFor(key(k), true)).not.toBeNull();
    expect(moveFor(key(k, { repeat: true }), true)).toBeNull();
    for (const m of ['metaKey', 'ctrlKey', 'altKey']) expect(moveFor(key(k, { [m]: true }), true)).toBeNull();
  }
  expect(moveFor(key('j', { repeat: true }), true)).toBe('next');
});

test('keeps its place in the list', () => {
  const ids = ['a', 'b', 'c'];
  expect(step(ids, null, 1)).toBe('a');
  expect(step(ids, 'b', 1)).toBe('c');
  expect(step(ids, 'c', 1)).toBe('c');
  expect(step(ids, 'a', -1)).toBe('a');
  expect(step([], 'a', 1)).toBeNull();
  // Once one is dealt with, the next takes its place.
  expect(stay(['a', 'c'], 'b', 1)).toBe('c');
  expect(stay(['a', 'b'], 'c', 2)).toBe('b');
  expect(stay([], 'c', 0)).toBeNull();
});

test('every card that asks for a yes or a no can be answered by key', async () => {
  const src = await Bun.file(new URL('../src/components/GateCard.tsx', import.meta.url)).text();
  // The free text cards send what was typed.
  const plain = [...src.matchAll(/<button\b[^>]*?className="btn (yes|no|primary)"[^>]*?>/g)].map((m) => m[0]).filter((b) => !b.includes('data-answer'));
  expect(plain.length).toBe(2);
});
