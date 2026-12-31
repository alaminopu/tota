import { expect, test } from 'bun:test';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import RoutineHistory from '../src/components/RoutineHistory';
import { nextRun, onDays, pastOf, whenNext } from '../src/lib/history';
import type { Routine, Run } from '../src/lib/types';
import type { Tota } from '../src/lib/useTota';

globalThis.localStorage ??= { getItem: () => null, setItem: () => {} } as unknown as Storage;

const run = (r: Partial<Run>) => ({ title: 'Task', mode: 'ask', status: 'done', gates: [], routineId: 'r', createdAt: 1, ...r }) as Run;
const routine = (r: Partial<Routine> = {}) => ({ id: 'r', title: 'R', enabled: true, createdAt: 0, trigger: { kind: 'schedule', channel: '', keyword: '', label: '', everyMinutes: 0, dailyAt: '09:00' }, ...r }) as Routine;

test('the history tells how each run ended, also of tasks that are gone or from before', () => {
  const history = [
    { at: 10, title: 'Deleted', runId: 'x', ended: 'error' as const, times: 1 },
    { at: 20, title: '', error: 'Slack is not connected.', times: 9 },
    { at: 30, title: 'Kept', runId: 'a', times: 1 },
    { at: 40, title: 'On it', runId: 'b', times: 1 },
  ];
  const runs = [run({ id: 'a', status: 'error', seen: true, createdAt: 30 }), run({ id: 'b', status: 'running', createdAt: 40 }), run({ id: 'old', createdAt: 5 }), run({ id: 'other', routineId: 'q' }), run({ id: 'c', status: 'review', createdAt: 50 })];
  const past = pastOf(routine({ history }), runs);
  expect(past.map((p) => [p.at, p.how])).toEqual([[50, 'needs'], [40, 'works'], [30, 'failed'], [20, 'failed'], [10, 'failed'], [5, 'ok']]);
  expect(past[3]).toMatchObject({ text: 'Slack is not connected.', times: 9 });
  expect(past[4].text).toContain('deleted');
  // Nobody decided about it, so it didn't work out.
  for (const ended of ['review', 'waiting', null] as const) expect(pastOf(routine({ history: [{ at: 1, title: 'T', runId: 'gone', ended, times: 1 }] }), [])[0].how).toBe('stopped');
});

test('a routine shows whether it worked, or that it has not run', () => {
  const show = (r: Routine, runs: Run[]) => renderToStaticMarkup(<RoutineHistory routine={r} tota={{ runs } as unknown as Tota} onOpen={() => {}} />);
  expect(show(routine(), [])).toContain('Has not run yet');
  const html = show(routine(), [run({ id: 'a' }), run({ id: 'b', status: 'error', createdAt: 2 })]);
  expect(html).toContain('2 runs, 1 failed');
  expect(html).toContain('>Failed<');
});

test('a schedule says when it runs next, the way Rust decides it', () => {
  const at = (h: number, d = 29) => new Date(2026, 11, d, h).getTime();
  expect(nextRun(routine({ createdAt: at(8) }), at(8))).toBe(at(9));
  // Made after nine, or already done today: tomorrow.
  expect(nextRun(routine({ createdAt: at(10) }), at(11))).toBe(at(9, 30));
  expect(nextRun(routine({ createdAt: at(1), lastFiredAt: at(9) }), at(11))).toBe(at(9, 30));
  // Missed while the computer slept: right away.
  expect(nextRun(routine({ createdAt: at(1, 28) }), at(11))).toBe(at(11));
  const every = routine({ createdAt: at(8), trigger: { ...routine().trigger, everyMinutes: 90 } });
  expect(whenNext(nextRun(every, at(9))!, at(9))).toBe('in 30 min');
  expect(whenNext(at(9, 30), at(10))).toStartWith('tomorrow at ');
  expect(whenNext(at(10, 31), at(10))).toMatch(/31.* at /);
  expect(whenNext(at(10, 31), at(10))).not.toContain('tomorrow');
  expect(nextRun(routine({ enabled: false }), at(8))).toBeNull();
  expect(nextRun(routine({ trigger: { ...routine().trigger, kind: 'slack' } }), at(8))).toBeNull();
});

test('a schedule can leave out days', () => {
  // The 1st of January 2027 is a Friday.
  const at = (d: number, h: number) => new Date(2027, 0, d, h).getTime();
  const on = (days: number[], more = {}) => routine({ createdAt: at(1, 10), trigger: { ...routine().trigger, days, ...more } });
  expect(nextRun(on([1, 2, 3, 4, 5]), at(1, 11))).toBe(at(4, 9));
  expect(nextRun(on([5]), at(1, 11))).toBe(at(8, 9));
  expect(nextRun(on([7]), at(3, 8))).toBe(at(3, 9));
  expect(nextRun(on([]), at(1, 11))).toBe(at(2, 9));
  expect(nextRun(on([1], { everyMinutes: 60 }), at(1, 12))).toBe(at(4, 0));
  expect([onDays(), onDays([5, 4, 3, 2, 1]), onDays([3, 1]), onDays([1, 2, 3, 4, 5, 6, 7])]).toEqual(['Every day', 'Weekdays', 'Mon, Wed', 'Every day']);
});

test('a routine that plans the day is known by what it does, not only by its name', async () => {
  const { plans } = await import('../src/components/RoutinesView');
  const { planFor } = await import('../src/lib/plan');
  expect(plans({ title: 'Morning plan', instruction: planFor(false).prompt })).toBe(true);
  expect(plans({ title: 'Plan my day', instruction: 'x' })).toBe(true);
  expect(plans({ title: 'x', instruction: 'x', startsWork: true })).toBe(true);
  expect(plans({ title: 'Weekly summary', instruction: 'Sum up the week' })).toBe(false);
});

test('a template keeps everything it says', async () => {
  const { TEMPLATES, fill, blank } = await import('../src/components/RoutinesView');
  for (const t of TEMPLATES) {
    const { name, trigger, ...rest } = t;
    const r = fill({ ...blank('/shop'), title: 'Old', workflow: 'none' }, t);
    expect({ name, ...r, trigger: r.trigger }).toMatchObject({ name, ...rest, trigger, workspace: '/shop' });
    if (!t.workflow) expect(r.workflow).toBe(blank('/shop').workflow);
  }
});
