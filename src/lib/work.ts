import { useRef } from 'react';
import { dayKey, listFor, reviewsFor, sortNeeds, taskOf } from './desk';
import { isActive, needsYou } from './format';
import { inLine } from './queue';
import type { Tota } from './useTota';

/** What there is to do, everywhere or in one project. */
export function useWork(tota: Tota, project?: string) {
  const runs = project ? tota.runs.filter((r) => r.workspace === project) : tota.runs;
  const desk = tota.desk && project ? { ...tota.desk, items: tota.desk.items.filter((i) => i.workspace === project), open: tota.desk.open.filter((i) => i.workspace === project) } : tota.desk;
  // A failure keeps its place until you leave, so nothing jumps once you have seen it.
  const kept = useRef(new Set<string>()).current;
  runs.forEach((r) => r.status === 'error' && !r.seen && kept.add(r.id));
  const needs = sortNeeds(runs.filter((r) => needsYou(r) || (!r.archived && r.status === 'error' && kept.has(r.id))));
  const working = runs.filter((r) => isActive(r.status) && r.status !== 'waiting' && !inLine(r));
  const queue = runs.filter(inLine);
  const onDesk = new Set(desk ? [...reviewsFor(desk, tota.runs), ...listFor('all', desk, tota.runs).flatMap((g) => g.items)].map((i) => taskOf(i, tota.runs)?.id) : []);
  const rest = runs.filter((r) => !r.archived && !needs.includes(r) && !onDesk.has(r.id) && !isActive(r.status));
  const today = dayKey(Date.now());
  return { runs, desk, needs, working, queue, rest, finished: rest.filter((r) => dayKey(r.updatedAt) === today && r.id !== desk?.plan?.runId) };
}
export type Work = ReturnType<typeof useWork>;
