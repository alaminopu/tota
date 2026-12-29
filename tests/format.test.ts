import { expect, test } from 'bun:test';
import { agoShort, needsYou, statusText } from '../src/lib/format';
import type { Run } from '../src/lib/types';
import cases from './needs.json';

const run = (r: Partial<Run>) => r as Run;

test('decisions count until they are made, failures until they are seen', () => {
  expect(needsYou(run({ status: 'waiting', seen: true }))).toBe(true);
  expect(needsYou(run({ status: 'review', seen: true }))).toBe(true);
  expect(needsYou(run({ status: 'error' }))).toBe(true);
  expect(needsYou(run({ status: 'error', seen: true }))).toBe(false);
  expect(needsYou(run({ status: 'stopped' }))).toBe(false);
});

test('an age always fits next to a task', () => {
  const day = 86_400_000;
  const ages = [0, 5 * 60_000, 3 * 3_600_000, 2 * day, 29 * day, 30 * day, 364 * day, 800 * day];
  expect(ages.map((a) => agoShort(Date.now() - a))).toEqual(['now', '5m', '3h', '2d', '29d', '1mo', '12mo', '2y']);
});

// The menu bar has the same rule in Rust, held to the same list.
test('what needs the user is the same here and in the menu bar', () => {
  for (const c of cases as { run: Partial<Run>; needs: string | null }[]) {
    const r = { gates: [], mode: 'code', ...c.run } as Run;
    expect([c.run, needsYou(r) ? statusText(r) : null]).toEqual([c.run, c.needs]);
  }
});

test('addresses read as what they lead to', async () => {
  const { linkName } = await import('../src/lib/format');
  expect(linkName('https://github.com/you/storefront/pull/212')).toBe('PR #212 in storefront');
  expect(linkName('https://gitlab.com/a/b/app/-/merge_requests/7')).toBe('MR !7 in app');
  expect(linkName('https://linear.app/acme/issue/ENG-1')).toBe('linear.app');
  expect(linkName('Opened https://x.y/pull/1')).toBeNull();
  expect(linkName('#support')).toBeNull();
});
