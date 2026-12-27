import { expect, test } from 'bun:test';
import { createSaver } from '../src/lib/saver';

type Settings = { a: number; b: number; list: string[] };

/** A saver whose saves finish only when the test says so. */
function setup() {
  let value: Settings = { a: 0, b: 0, list: [] };
  const saves: { value: Settings; done: () => void; fail: () => void }[] = [];
  const errors: unknown[] = [];
  const update = createSaver<Settings>({
    get: () => value,
    set: (v) => (value = v),
    save: (v) => new Promise((done, fail) => saves.push({ value: v, done: () => done(v), fail: () => fail(new Error('disk full')) })),
    failed: (e) => errors.push(e),
  });
  const settle = () => new Promise((r) => setTimeout(r, 0));
  return { update, saves, errors, settle, now: () => value };
}

test('two quick changes are saved one after the other and both stay', async () => {
  const t = setup();
  const both = [t.update({ a: 1 }), t.update({ b: 2 })];
  await t.settle();
  expect(t.saves).toHaveLength(1);
  t.saves[0].done();
  await t.settle();
  expect(t.saves[1].value).toEqual({ a: 1, b: 2, list: [] });
  t.saves[1].done();
  expect(await Promise.all(both)).toEqual([true, true]);
  expect(t.now()).toEqual({ a: 1, b: 2, list: [] });
});

test('two changes to the same list both stay', async () => {
  const t = setup();
  void t.update((s) => ({ list: [...s.list, 'one'] }));
  void t.update((s) => ({ list: [...s.list, 'two'] }));
  await t.settle();
  t.saves[0].done();
  await t.settle();
  t.saves[1].done();
  await t.settle();
  expect(t.now().list).toEqual(['one', 'two']);
});

test('a failed save is undone and reported, and the next one still works', async () => {
  const t = setup();
  const first = t.update({ a: 1 });
  const second = t.update({ b: 2 });
  await t.settle();
  expect(t.now().a).toBe(1);
  t.saves[0].fail();
  await t.settle();
  t.saves[1].done();
  expect(await Promise.all([first, second])).toEqual([false, true]);
  expect(t.now()).toEqual({ a: 0, b: 2, list: [] });
  expect(t.errors).toHaveLength(1);
});
