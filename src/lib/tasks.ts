import { isActive, needsYou } from './format';
import type { Run } from './types';

export type Shelf = 'all' | 'open' | 'done' | 'failed' | 'stopped' | 'archived';

/** Nothing is left to decide, so it may be swept up with others. A failure is only news. */
export const settled = (r: Run) => !isActive(r.status) && r.status !== 'review' && (r.status === 'error' ? !r.proposals?.some((p) => p.state === 'ready') : !needsYou(r));

/** Tasks by how they ended. Archived ones are only on their own shelf. */
export function shelves(runs: Run[]): Record<Shelf, Run[]> {
  const all = runs.filter((r) => !r.archived);
  return {
    all,
    // Changes that wait for a decision are not finished either.
    open: all.filter((r) => isActive(r.status) || r.status === 'review'),
    done: all.filter((r) => r.status === 'done'),
    failed: all.filter((r) => r.status === 'error'),
    stopped: all.filter((r) => r.status === 'stopped'),
    archived: runs.filter((r) => r.archived),
  };
}

/** The threads started from a task, newest first. */
export const threadsOf = (runs: Run[], id: string) => runs.filter((r) => r.parent === id).sort((a, b) => b.createdAt - a.createdAt);

/** Threads this task still waits to hear from. */
export const awaited = (runs: Run[], id: string) => runs.filter((r) => r.reportTo?.includes(id));

/** Each task followed by its own threads. One whose parent is not in the list stands by itself. */
export function nested(runs: Run[]): { run: Run; depth: number }[] {
  const here = new Set(runs.map((r) => r.id));
  const seen = new Set<string>();
  const out: { run: Run; depth: number }[] = [];
  const add = (r: Run, depth: number) => {
    if (seen.has(r.id)) return;
    seen.add(r.id);
    out.push({ run: r, depth });
    for (const c of runs) if (c.parent === r.id) add(c, depth + 1);
  };
  for (const r of runs) if (!r.parent || !here.has(r.parent)) add(r, 0);
  return out;
}
