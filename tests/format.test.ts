import { expect, test } from 'bun:test';
import { needsYou } from '../src/lib/format';
import type { Run } from '../src/lib/types';

const run = (r: Partial<Run>) => r as Run;

test('decisions count until they are made, failures until they are seen', () => {
  expect(needsYou(run({ status: 'waiting', seen: true }))).toBe(true);
  expect(needsYou(run({ status: 'review', seen: true }))).toBe(true);
  expect(needsYou(run({ status: 'error' }))).toBe(true);
  expect(needsYou(run({ status: 'error', seen: true }))).toBe(false);
  expect(needsYou(run({ status: 'stopped' }))).toBe(false);
});
