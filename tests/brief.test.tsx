import { expect, test } from 'bun:test';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import BriefCard, { wayTo } from '../src/components/Brief';
import { Board } from '../src/components/Today';
import { dayName, openOnes } from '../src/lib/brief';
import { dayKey, moveDay } from '../src/lib/desk';
import { briefFor, lastDay } from '../src/dev/brief';
import type { Brief, Desk, Note, Run } from '../src/lib/types';
import type { Tota } from '../src/lib/useTota';

globalThis.localStorage ??= { getItem: () => null, setItem: () => {} } as unknown as Storage;

const yesterday = moveDay(dayKey(Date.now()), -1);
const source = { kind: 'slack', id: '1', label: '#eng' } as const;
const note = (n: Partial<Note>) => ({ id: n.text ?? 'n', kind: 'follow_up', text: 'Tell Maya', who: '', day: yesterday, at: 1, ...n, from: { key: 'k', kind: 'mention', title: 'Slow deploys', url: 'https://acme.slack.com/p1', workspace: '/a/shop', source, ...n.from } }) as Note;
const brief = (b: Partial<Brief>) => ({ day: yesterday, recap: '', facts: { finished: 0, failed: 0, opened: 0, merged: 0, sent: 0 }, decisions: [], followUps: [], ...b }) as Brief;
const desk = (b?: Brief) => ({ checkedAt: 1, items: [], open: [], errors: [], startedToday: 0, teamNote: '', brief: b }) as Desk;
const run = (r: Partial<Run>) => ({ id: 'r', title: 'Task', mode: 'ask', status: 'done', gates: [], workspace: '/a/shop', ...r }) as Run;
const tota = (b?: Brief, runs: Run[] = []) => ({ desk: desk(b), runs, config: { recentWorkspaces: ['/a/shop'], desk: { projects: {} } }, workspace: null, pi: null }) as unknown as Tota;
const none = () => {};
const card = (b?: Brief, runs?: Run[]) => renderToStaticMarkup(<BriefCard tota={tota(b, runs)} onOpen={none} onPr={none} />);

test('days are called what you would call them', () => {
  expect(['2026-12-31', '2026-12-30', '2026-12-27'].map((d) => dayName(d, '2026-12-31'))).toEqual(['Today', 'Yesterday', new Date('2026-12-27T12:00').toLocaleDateString([], { weekday: 'long' })]);
  // A week ago has the same name as today.
  expect(dayName('2026-12-24', '2026-12-31')).toContain('24');
  // From Monday it goes back to Friday.
  expect(lastDay('2026-12-28')).toBe('2026-12-25');
});

test('the card has the recap, the decisions and what is left to follow up on', () => {
  const html = card(brief({
    recap: 'You found the slow step.', facts: { finished: 1, failed: 2, opened: 0, merged: 3, sent: 0 },
    decisions: [note({ kind: 'decision', text: 'Wait until Tuesday' })],
    followUps: [note({ who: 'Maya' }), note({ text: 'Old one', day: '2020-01-02' }), note({ text: 'Ticked', doneAt: 5 })],
  }));
  for (const has of ['Yesterday', 'You found the slow step.', '1 task<', '2 failed', '3 merged', 'Wait until Tuesday', 'Tell Maya', 'Maya</span>', '#eng', 'Open in Slack', dayName('2020-01-02', dayKey(Date.now())), 'aria-label="Remove Wait until Tuesday"', 'class="count">2<']) expect(html).toContain(has);
  for (const not of ['opened', ' sent']) expect(html).not.toContain(not);
  // Only follow-ups are ticked off, each by its name.
  expect(html.match(/type="checkbox"/g)).toHaveLength(3);
  expect(html).toMatch(/aria-label="Done: Ticked"[^>]*checked=""|checked=""[^>]*aria-label="Done: Ticked"/);
  expect(html.match(/checked=""/g)).toHaveLength(1);
});

test('a click leads to the task, the pull request or the address, and to nothing when all are gone', () => {
  const from = (f: object) => brief({ followUps: [note({ from: f as Note['from'] })] });
  const task = { key: 'r', kind: 'task', source: null, url: '' };
  expect(card(from(task), [run({})])).toContain('title="Open the task"');
  const gone = card(from(task));
  expect(gone).toContain('From a task that was deleted');
  expect(gone).not.toContain('<button class="desk-main"');
  expect(card(from({ ...task, url: 'https://linear.app/x', source: { kind: 'linear', id: '1', label: 'ENG-1' } }))).toContain('Open in Linear');
  expect(card(from({ kind: 'pr', url: 'https://github.com/a/b/pull/4', source: { kind: 'github', id: '4', label: 'PR #4' } }))).toContain('Read the changes');
  expect(card(from({ url: 'javascript:alert(1)' }))).not.toContain('<button class="desk-main"');
});

test('a pull request is opened by its own number, whatever the note came from', async () => {
  const url = 'https://github.com/a/b/pull/40';
  const open = (from: object, items: object[] = []) => {
    const t = tota();
    t.desk!.items = items as Desk['items'];
    const pages: Parameters<Parameters<typeof wayTo>[2]['onPr']>[0][] = [];
    wayTo(note({ from: from as Note['from'] }), t, { onOpen: none, onPr: (p) => pages.push(p) })!.go();
    return pages[0];
  };
  const started: [string, any][] = [];
  const { mockIPC, clearMocks } = await import('@tauri-apps/api/mocks');
  globalThis.window ??= globalThis as never;
  mockIPC((cmd, args) => void started.push([cmd, args]));
  // The task is gone, and it was about an issue.
  const page = open({ key: 'deleted', kind: 'task', url, source: { kind: 'linear', id: 'b2c3-uuid', label: 'ENG-103', url: 'https://linear.app/x' } });
  expect(page.label).toBe('PR #40');
  await page.start();
  expect(started[0][0]).toBe('start_run');
  expect(started[0][1].req.prompt).toContain('#40');
  expect(started[0][1].req.source).toEqual({ kind: 'github', id: '40', label: 'PR #40', url });
  // A review only starts from the desk while it is there.
  const review = { key: 'review:40', kind: 'review', url, source: { kind: 'github', id: '40', label: 'PR #40', url } };
  await open(review).start();
  await open(review, [review]).start();
  expect(started.slice(1).map(([cmd]) => cmd)).toEqual(['start_run', 'start_desk_item']);
  expect(open({ ...review, url: 'https://gitlab.com/a/b/-/merge_requests/7' }).label).toBe('MR !7');
  clearMocks();
});

test('it is above the plan on Today only, and not there with nothing to show', () => {
  expect(card()).toBe('');
  const t = tota(brief({ followUps: [note({})] }));
  t.desk!.plan = { at: 1, runId: 'p', intro: '', steps: [] };
  const work = { runs: [], desk: t.desk, needs: [], working: [], queue: [], rest: [], finished: [] };
  const board = (project?: string) => renderToStaticMarkup(<Board tota={t} work={work} project={project} onOpen={none} onSettings={none} onPr={none} />);
  expect(board().indexOf('Tell Maya')).toBeGreaterThan(0);
  expect(board().indexOf('Tell Maya')).toBeLessThan(board().indexOf('Your plan for today'));
  expect(board('/a/shop')).not.toContain('Tell Maya');
});

test('a long list starts short', () => {
  const many = Array.from({ length: 8 }, (_, i) => note({ text: `Thing ${i}` }));
  const html = card(brief({ followUps: many }));
  expect(html).toContain('Show 3 more');
  expect(html).not.toContain('Thing 5');
  expect(openOnes(brief({ followUps: many }))).toBe(8);
});

test('the preview has something to go to for each', () => {
  const items = ['Add saved carts', 'That fixed it', 'Capacity model', 'Translate the checkout'].map((title) => ({ key: title, kind: 'issue', title, url: 'https://example.com', workspace: '', source }));
  const b = briefFor(brief({}), { ...desk(), items } as unknown as Desk, [run({ id: 'pr' }), run({ id: 'reply' })]);
  expect([...b.decisions, ...b.followUps].every((n) => n.from.key && n.from.title)).toBe(true);
  expect(new Set([...b.decisions, ...b.followUps].map((n) => n.id)).size).toBe(6);
});
