import type { Desk, DeskItem, Message, PlanStep, Run, StartRequest } from './types';
import { taskOf } from './desk';
import { canEdit, isActive, needsYou } from './format';

/** Known by its title, so the button on Today can show that it is on its way. */
export const PLAN_TITLE = 'Plan my day';
export const planRequest: Omit<StartRequest, 'workspace'> = {
  title: PLAN_TITLE,
  mode: 'ask',
  prompt: 'What should I work on today? Look at what came of the last day I worked, what was decided and what I have to follow up on. Then look at my calendar, what waits for me and what is new, and put it in the best order.',
};
/** What it may do is asked for in the same words, so that the plan and the work belong together. */
export const planFor = (starts: boolean): typeof planRequest =>
  starts ? { ...planRequest, prompt: `${planRequest.prompt} Then have Tota start on what it can do in that plan.`, noAsk: true } : planRequest;
/** So many things it may start without asking. The same as in plan.rs. */
export const STARTS = 5;
/** A task that hands out work from the day. It edits nothing itself. */
export const plansDay = (r: Run) => r.mode === 'ask' && !canEdit(r) && !r.source && !r.parent && (!!r.readDay || r.title === PLAN_TITLE);
export const planning = (runs: Run[]) => runs.find((r) => r.title === PLAN_TITLE && isActive(r.status));

export type Step = PlanStep & { item?: DeskItem; run?: Run; done: boolean };

/** The plan as it stands now. What left the desk, or no longer waits for you, is done. */
export function stepsOf(desk: Pick<Desk, 'plan' | 'items'>, runs: Run[]): Step[] {
  return (desk.plan?.steps ?? []).map((s) => {
    if (s.kind === 'task') {
      const run = runs.find((r) => r.id === s.key);
      return { ...s, run, done: !run || !!run.archived || !(isActive(run.status) || needsYou(run) || run.status === 'error') };
    }
    const item = desk.items.find((i) => i.key === s.key);
    return { ...s, item, run: item && taskOf(item, runs), done: !item || item.dismissed };
  });
}

/** Where a task shows the plan it made: the last one, while it is still the plan. */
export function planIn(messages: Message[], plan: Desk['plan'], run: string): Message | undefined {
  return plan?.runId === run ? [...messages].reverse().find((m) => m.tool === 'your_day' && m.ok === true && m.text === 'A plan for today') : undefined;
}
