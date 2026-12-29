import { describe, expect, test } from 'bun:test';
import { aroundNow, brief, deskGroups, glance, greeting, itemState, KINDS, listFor, moveDay, reviewsFor, sortNeeds, span, weekOf } from '../src/lib/desk';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import DeskList from '../src/components/DeskList';
import type { Tota } from '../src/lib/useTota';
import { needsYou, statusText } from '../src/lib/format';
import type { CalEvent, Desk, DeskItem, Proposal, Run } from '../src/lib/types';

const run = (r: Partial<Run>) => ({ id: 'r', status: 'done', gates: [], updatedAt: 1, ...r }) as Run;
const item = (i: Partial<DeskItem>) => ({ key: 'k', kind: 'issue', priority: 0, at: 1, checks: '', review: '', isDraft: false, dismissed: false, ...i }) as DeskItem;
const ready = (kind: Proposal['kind'], state: Proposal['state'] = 'ready') => ({ id: 'p', kind, target: '', title: '', body: 'x', state, url: '' }) as Proposal;

describe('days', () => {
  test('a week starts on Monday, also for a Sunday', () => {
    expect(weekOf('2026-12-27')).toEqual(['2026-12-21', '2026-12-22', '2026-12-23', '2026-12-24', '2026-12-25', '2026-12-26', '2026-12-27']);
    expect(weekOf('2026-12-28')[0]).toBe('2026-12-28');
  });
  test('moving crosses months, years and clock changes', () => {
    expect(moveDay('2026-12-31', 1)).toBe('2027-01-01');
    expect(moveDay('2026-03-28', 2)).toBe('2026-03-30');
    expect(moveDay('2026-10-26', -2)).toBe('2026-10-24');
  });
  test('words for times', () => {
    expect([greeting(3), greeting(8), greeting(13), greeting(20)]).toEqual(['Good evening', 'Good morning', 'Good afternoon', 'Good evening']);
    expect([span(20_000), span(45 * 60_000), span(60 * 60_000), span(95 * 60_000)]).toEqual(['1 min', '45 min', '1 h', '1 h 35 min']);
  });
});

describe('what needs you', () => {
  test('something ready to send needs you until it is sent or dismissed', () => {
    expect(needsYou(run({ proposals: [ready('slack_reply')] }))).toBe(true);
    expect(needsYou(run({ proposals: [ready('slack_reply', 'sent')] }))).toBe(false);
    expect(needsYou(run({ status: 'running', proposals: [ready('slack_reply')] }))).toBe(false);
    expect(statusText(run({ proposals: [ready('slack_reply')] }))).toBe('Reply ready');
    expect(statusText(run({ proposals: [ready('pr_review')] }))).toBe('Review ready');
  });
  test('questions come first, failures last, oldest first within a kind', () => {
    const order = sortNeeds([
      run({ id: 'failed', status: 'error' }),
      run({ id: 'new', status: 'review', updatedAt: 9 }),
      run({ id: 'old', status: 'review', updatedAt: 2 }),
      run({ id: 'reply', proposals: [ready('slack_reply')] }),
      run({ id: 'plan', status: 'waiting', gates: [{ id: 'g', kind: 'plan', payload: {} }] }),
      run({ id: 'question', status: 'waiting', gates: [{ id: 'g', kind: 'question', payload: {} }] }),
    ]).map((r) => r.id);
    expect(order).toEqual(['question', 'plan', 'reply', 'old', 'new', 'failed']);
  });
});

describe('the desk', () => {
  test('urgent issues lead, items with a finished task go last, busy ones are shown elsewhere', () => {
    const runs = [run({ id: 'done' }), run({ id: 'busy', status: 'running' })];
    const groups = deskGroups(
      [
        item({ key: 'none' }), item({ key: 'low', priority: 4 }), item({ key: 'urgent', priority: 1 }), item({ key: 'handled', priority: 1, runId: 'done' }),
        item({ key: 'busy', runId: 'busy' }), item({ key: 'away', dismissed: true }), item({ key: 'pr', kind: 'review' }),
      ],
      runs,
    );
    expect(groups.map((g) => [g.kind, g.items.map((i) => i.key)])).toEqual([['review', ['pr']], ['issue', ['urgent', 'low', 'none', 'handled']]]);
  });
  test('says the most important thing about a pull request', () => {
    expect(itemState(item({ kind: 'pr', checks: 'fail', review: 'APPROVED' }))?.text).toBe('Checks failed');
    expect(itemState(item({ kind: 'pr', checks: 'pass', review: 'APPROVED' }))?.text).toBe('Approved');
    expect(itemState(item({ kind: 'pr', checks: 'pass', review: 'APPROVED', isDraft: true }))?.text).toBe('Draft');
    expect(itemState(item({ kind: 'review', checks: 'pass' }))).toBeNull();
  });
});

test('finds the meeting going on and the next one', () => {
  const e = (id: string, start: number, end: number, allDay = false) => ({ id, start, end, allDay }) as CalEvent;
  const { current, next } = aroundNow([e('holiday', 0, 100, true), e('a', 10, 20), e('b', 20, 30), e('c', 40, 50)], 20);
  expect([current?.id, next?.id]).toEqual(['b', 'c']);
});

test('sums up the morning in one sentence', () => {
  const review = run({ report: { verdict: 'comment', summary: '', walkthrough: [], findings: [] }, proposals: [ready('pr_review')] });
  expect(brief([review, review, run({ proposals: [ready('slack_reply')] })], 0, 0, 2)).toBe('2 reviews and 1 reply ready for you, 2 meetings left today.');
  expect(brief([], 0, 0, 0)).toBe('Nothing is waiting on you.');
  expect(brief([], 1, 4, 0)).toBe('1 task in progress, nothing waiting on you.');
  expect(brief([], 0, 1, 0)).toBe('1 thing on your desk.');
  expect(glance([review, review, run({ proposals: [ready('slack_reply')] })], 0, 3).map((p) => `${p.n} ${p.word}: ${p.name}`)).toEqual(['3 need you: 2 reviews ready to post, 1 reply ready to send', '3 to do: 3 things to do']);
  expect(glance([], 0, 0)).toEqual([]);
});

test('Team shows pull requests by who wrote them, and All shows every one', () => {
  const pull = (kind: DeskItem['kind'], n: number, team: boolean) => ({ key: `${kind}:${n}`, kind, title: '', url: `u${n}`, team, at: n, source: { kind: 'github', id: String(n), label: '' } }) as unknown as DeskItem;
  const desk = { items: [pull('review', 1, true), pull('review', 2, false), pull('pr', 3, true), pull('issue', 4, false)], open: [pull('open', 5, true), pull('open', 6, false)] };
  const keys = (w: 'all' | 'mine' | 'team') => listFor(w, desk, []).flatMap((g) => g.items.map((i) => i.key));
  expect(keys('all')).toHaveLength(4);
  expect(keys('team')).toEqual(['pr:3', 'open:5']);
  expect(keys('mine')).toEqual(['pr:3', 'issue:4']);
  // While a review of it is busy or has something to say, that is where it is shown.
  const review = (r: Partial<Run>) => [run({ source: { kind: 'github', id: '5', label: '', url: 'u5' } as Run['source'], ...r })];
  const has = (runs: Run[]) => listFor('team', desk, runs).some((g) => g.kind === 'open');
  expect([has(review({ status: 'running' })), has(review({ proposals: [ready('slack_reply')] })), has(review({}))]).toEqual([false, false, true]);
});

test('every kind of work has exactly one place on Today, and no choice of list hides a review', () => {
  const kinds = KINDS.map((k) => item({ key: k.kind, kind: k.kind, url: k.kind }));
  const desk = { items: [{ ...kinds[0], key: 'team review', viaTeam: true, at: 9 }, ...kinds], open: [] };
  // Someone who asked for you by name comes first.
  const reviews = reviewsFor(desk, []).map((i) => i.key);
  expect(reviews).toEqual(['review', 'team review']);
  const reviewed = desk.items.map((i) => (i.key === 'review' ? { ...i, runId: 'done' } : i));
  expect(reviewsFor({ items: reviewed }, []).map((i) => i.key)).toEqual(['review', 'team review']);
  const rest = (w: 'all' | 'mine') => listFor(w, desk, []).flatMap((g) => g.items.map((i) => i.key));
  expect([...reviews, ...rest('all')].sort()).toEqual(desk.items.map((i) => i.key).sort());
  expect(rest('mine')).toEqual(rest('all'));

  // On the screen it is there with each choice.
  const tota = { runs: [], config: { recentWorkspaces: ['/p'], desk: { projects: {} } } } as unknown as Tota;
  const items = desk.items.map((i) => ({ ...i, title: i.key, workspace: '/p', source: { kind: 'github', id: i.key, label: '#1' } }) as DeskItem);
  const before = globalThis.localStorage;
  for (const whose of ['all', 'mine', 'team']) {
    globalThis.localStorage = { getItem: () => whose, setItem: () => {} } as unknown as Storage;
    const page = renderToStaticMarkup(createElement(DeskList, { tota, desk: { items, open: [], errors: [], checkedAt: 1 } as unknown as Desk, onOpen: () => {}, onPr: () => {} }));
    expect(page.split('Waiting for your review')).toHaveLength(2);
  }
  globalThis.localStorage = before;
});
