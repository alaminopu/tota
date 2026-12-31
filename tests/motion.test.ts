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

test('words that fade stay easy to read', () => {
  const faintest = Number(css.match(/@keyframes breathe-text \{ to \{ opacity: ([\d.]+)/)![1]);
  expect(css).toContain('.shimmer { color: var(--ink); animation: breathe-text ');
  const light = (hex: number[]) => hex.map((v) => v / 255).map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)).reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
  const colors = (name: string) => [...css.matchAll(new RegExp(`^  --${name}: #([0-9a-f]{3,6});`, 'gm'))].map((m) => (m[1].length === 3 ? [...m[1]].map((c) => c + c).join('') : m[1]).match(/../g)!.map((h) => parseInt(h, 16)));
  const [ink, ground] = [colors('ink'), colors('sheet')];
  expect([ink.length, ground.length]).toEqual([2, 2]);
  ink.forEach((c, theme) => {
    const on = ground[theme];
    const [a, b] = [light(c.map((v, i) => v * faintest + on[i] * (1 - faintest))), light(on)];
    expect((Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05)).toBeGreaterThan(4.5);
  });
});
