import { needsYou } from './format';
import { inLine } from './queue';
import type { Message, Part, Run } from './types';

/** The task that was made from a part, if it is still there. */
export const taskOf = (runs: Run[], research: string, p: Part) => runs.find((r) => r.parent === research && r.part?.id === p.id);

/** What became of a part, in a word or two. */
export function stateOf(r: Run): string {
  if (inLine(r) || r.status === 'queued') return 'Waiting';
  if (r.status === 'running') return 'Working';
  if (r.status === 'error') return 'Failed';
  if (r.status === 'stopped') return 'Stopped';
  if (needsYou(r)) return 'Needs you';
  return r.outcome === 'discarded' ? 'Discarded' : 'Done';
}

/** What it needs went wrong, so it won't start by itself. The engine says why in `lineWhy`. */
export const isStuck = (runs: Run[], r: Run) =>
  !!r.part?.needs.some((id) => {
    const need = runs.find((x) => x.parent === r.parent && x.part?.id === id);
    return !need || ['Failed', 'Stopped', 'Discarded'].includes(stateOf(need));
  });

/** What the user ticked or unticked. The rest starts ticked, unless it had a task before. */
export type Ticks = Record<string, boolean>;
export const isTicked = (ticks: Ticks, p: Part) => ticks[p.id] ?? !p.run;

/** With one ticked, so is what it needs. With one unticked, what needs it can't start either. */
export function tick(parts: Part[], ticks: Ticks, id: string, on: boolean): Ticks {
  const next = { ...ticks, [id]: on };
  const along = on ? parts.filter((p) => !p.run && parts.find((x) => x.id === id)?.needs.includes(p.id)) : parts.filter((p) => p.needs.includes(id));
  return along.reduce((all, p) => (isTicked(all, p) === on ? all : tick(parts, all, p.id, on)), next);
}

/** Where the parts were last handed in. */
export const partsIn = (messages: Message[]) => [...messages].reverse().find((m) => m.tool === 'submit_parts' && m.ok);
