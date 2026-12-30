import { expect, test } from 'bun:test';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import DayPlan, { PlanButton } from '../src/components/DayPlan';
import DeskList from '../src/components/DeskList';
import { Board } from '../src/components/Today';
import Composer from '../src/components/Composer';
import GateCard from '../src/components/GateCard';
import { PLAN_TITLE, planFor, planIn, stepsOf } from '../src/lib/plan';
import type { Desk, DeskItem, Message, PlanStep, Run } from '../src/lib/types';
import type { Tota } from '../src/lib/useTota';

globalThis.localStorage ??= { getItem: () => null, setItem: () => {} } as unknown as Storage;

const source = { kind: 'linear', id: '1', label: 'ENG-1' } as const;
const item = (i: Partial<DeskItem>) => ({ key: 'k', kind: 'issue', title: 'Item', source, workspace: '/a/shop', priority: 0, at: 1, checks: '', review: '', isDraft: false, dismissed: false, additions: 0, deletions: 0, url: '', who: '', state: '', ...i }) as DeskItem;
const run = (r: Partial<Run>) => ({ id: 'r', title: 'Task', mode: 'ask', status: 'done', gates: [], workspace: '/a/shop', ...r }) as Run;
const step = (key: string, kind: PlanStep['kind'] = 'issue') => ({ key, kind, title: `Step ${key}`, why: `Because ${key}`, url: '', workspace: '' }) as PlanStep;
const plan = (...steps: PlanStep[]) => ({ at: 1, runId: 'p', intro: 'Start small.', steps });
const desk = (d: Partial<Desk>) => ({ checkedAt: 1, items: [], open: [], errors: [], startedToday: 0, teamNote: '', ...d }) as Desk;
const tota = (d: Desk, runs: Run[] = []) => ({ desk: d, runs, config: { recentWorkspaces: ['/a/shop'], desk: { projects: {} } }, workspace: null }) as unknown as Tota;
const none = () => {};

test('what left the desk or no longer waits for you is ticked off', () => {
  const steps = [step('here'), step('gone'), step('away'), ...['waits', 'works', 'failed', 'over', 'archived', 'deleted'].map((k) => step(k, 'task'))];
  const runs = [run({ id: 'waits', status: 'review' }), run({ id: 'works', status: 'running' }), run({ id: 'failed', status: 'error', seen: true }), run({ id: 'over' }), run({ id: 'archived', status: 'review', archived: true })];
  const left = stepsOf({ plan: plan(...steps), items: [item({ key: 'here' }), item({ key: 'away', dismissed: true })] }, runs).filter((s) => !s.done);
  expect(left.map((s) => s.key)).toEqual(['here', 'waits', 'works', 'failed']);
});

test('the plan shows each step once, with its reason, and the lists below leave it out', () => {
  const d = desk({ plan: plan(step('a'), step('gone')), items: [item({ key: 'a', title: 'Fix search' }), item({ key: 'b', title: 'Fix login' })] });
  const card = renderToStaticMarkup(<DayPlan tota={tota(d)} onOpen={none} onPr={none} onAgain />);
  for (const has of ['Start small.', 'Fix search', 'Because a', 'Step gone', '1 of 2 done']) expect(card).toContain(has);
  // The reason was for doing it.
  expect(card).not.toContain('Because gone');
  const list = renderToStaticMarkup(<DeskList tota={tota(d)} desk={d} planned={['a', 'gone']} onOpen={none} onPr={none} />);
  expect(list).toContain('Fix login');
  expect(list).not.toContain('Fix search');
  const over = renderToStaticMarkup(<DayPlan tota={tota(desk({ plan: plan(step('gone')) }))} onOpen={none} onPr={none} />);
  expect(over).toContain('All done');
  expect(over).not.toContain('Plan again');
  expect(renderToStaticMarkup(<DayPlan tota={tota(desk({}))} onOpen={none} onPr={none} />)).toBe('');
});

test('the button says when a plan is on its way', () => {
  const button = (runs: Run[]) => renderToStaticMarkup(<PlanButton tota={tota(desk({}), runs)} onOpen={none} />);
  expect(button([run({ title: PLAN_TITLE })])).toContain('Plan my day');
  expect(button([run({ title: PLAN_TITLE, status: 'running' })])).toContain('Planning your day');
});

test('a task shows the plan where it last made it, while it is still the plan', () => {
  const m = (id: string, more: Partial<Message>) => ({ id, role: 'tool', tool: 'your_day', text: 'A plan for today', ok: true, at: 1, ...more }) as Message;
  const all = [m('1', {}), m('2', {}), m('3', { ok: false }), m('4', { text: 'Calendar, tools and tasks' })];
  expect(planIn(all, plan(), 'p')?.id).toBe('2');
  expect(planIn(all, plan(), 'other')).toBeUndefined();
  expect(planIn(all, null, 'p')).toBeUndefined();
});

test('what the agent would start is shown first, and can never be allowed for good', () => {
  const card = (items: object[]) => renderToStaticMarkup(<GateCard run={run({ status: 'waiting' })} gate={{ id: 'g', kind: 'day', payload: { items, kinds: [] } }} tota={{ integrations: [] } as unknown as Tota} />);
  const one = card([item({ key: 'a', title: 'Fix search' })]);
  for (const has of ['Let Tota work on this?', 'Fix search', 'ENG-1', 'shop', 'Plan it', 'Decline']) expect(one).toContain(has);
  for (const not of ['ask again', 'Allow']) expect(one).not.toContain(not);
  expect(card([item({ key: 'a' }), item({ key: 'b' })])).toContain('these 2?');
});

test('a task in the plan is not listed a second time', () => {
  const d = desk({ plan: plan(step('waits', 'task')) });
  const runs = [run({ id: 'waits', title: 'Only once', status: 'review' }), run({ id: 'other', title: 'The other', status: 'review' })];
  const t = { ...tota(d, runs), pi: null } as Tota;
  const work = { runs, desk: d, needs: runs, working: [], queue: [], rest: [], finished: [] };
  const board = (project?: string) => renderToStaticMarkup(<Board tota={t} work={work} project={project} onOpen={none} onSettings={none} onPr={none} />);
  expect(board().match(/run-title">Only once/g)).toHaveLength(1);
  expect(board()).toContain('The other');
  // What it needs can be dealt with right here, but in the task that made the plan a click leads to it.
  const card = (onAgain?: boolean) => renderToStaticMarkup(<DayPlan tota={t} onOpen={none} onPr={none} onAgain={onAgain} />);
  expect(card(true)).toContain('Show what Only once needs');
  expect(card()).not.toContain('Show what');
  // A project has no plan of its own, so there nothing may be missing.
  expect(board('/a/shop').match(/run-title">Only once/g)).toHaveLength(1);
});

test('a plan can start work by itself, wherever the user meets it', () => {
  const t = (planStarts: boolean) => ({ ...tota(desk({})), config: { ...tota(desk({})).config, planStarts } }) as Tota;
  const button = (on: boolean) => renderToStaticMarkup(<PlanButton tota={t(on)} onOpen={none} />);
  expect(button(false)).toContain('Plan only');
  expect(button(true)).toContain('Plan and start');
  expect(planFor(true).noAsk).toBe(true);
  expect(planFor(false).noAsk).toBeUndefined();

  const card = (r: Partial<Run>) => renderToStaticMarkup(<GateCard run={run({ status: 'waiting', mode: 'ask', ...r })} gate={{ id: 'g', kind: 'day', payload: { items: [item({ key: 'a' })] } }} tota={{ integrations: [] } as unknown as Tota} />);
  expect(card({ readDay: true })).toContain('ask again');
  // It was already told so, and asks because it reached its limit.
  expect(card({ readDay: true, dayStarted: 4 })).toContain('ask again');
  expect(card({ readDay: true, dayStarted: 5 })).not.toContain('ask again');
  expect(card({ readDay: true, noAsk: true })).not.toContain('ask again');

  const box = (r: Partial<Run>) => renderToStaticMarkup(<Composer tota={{ ...t(false), workspace: null } as Tota} run={run({ mode: 'ask', ...r })} drafts={{ texts: {}, pictures: {}, options: { mode: 'code', withLocal: null }, access: {}, sending: {}, locks: new Set() } as never} onStarted={none} />);
  for (const status of ['running', 'waiting', 'done'] as const) expect(box({ title: PLAN_TITLE, status })).toContain('Asks first');
  expect(box({ title: PLAN_TITLE, status: 'running', noAsk: true })).toContain('Starts work');
  // Any other question has nothing to start.
  expect(box({ title: 'Why?', status: 'running' })).not.toContain('Asks first');
});
