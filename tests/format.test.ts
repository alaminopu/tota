import { expect, test } from 'bun:test';
import { agoShort, needsYou } from '../src/lib/format';
import type { Run } from '../src/lib/types';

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
