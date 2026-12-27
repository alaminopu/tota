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
