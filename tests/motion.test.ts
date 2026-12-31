import { expect, test } from 'bun:test';

const css = await Bun.file(new URL('../src/styles.css', import.meta.url)).text();

test('what moves for as long as a task runs costs next to nothing', () => {
  // Only these are moved by the graphics chip. For anything else the whole window is worked out again, 60 times a second.
  const cheap = ['opacity', 'transform'];
  const names = [...css.matchAll(/animation:([^;}]*\binfinite\b[^;}]*)/g)].map((m) => m[1].trim().split(/\s+/)[0]);
  expect(names.length).toBeGreaterThan(3);
  for (const name of new Set(names)) {
    const at = css.indexOf(`@keyframes ${name} {`);
    expect([name, at >= 0]).toEqual([name, true]);
    // Up to the brace that closes it.
    let depth = 0;
    let end = css.indexOf('{', at);
    do depth += { '{': 1, '}': -1 }[css[end++]] ?? 0;
    while (depth);
    const moved = [...css.slice(at, end).matchAll(/([\w-]+)\s*:/g)].map((m) => m[1]);
    expect([name, moved.filter((p) => !cheap.includes(p))]).toEqual([name, []]);
  }
});
