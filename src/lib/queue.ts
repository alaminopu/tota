import type { Run } from './types';

/** Waits for its turn, and has not started. */
export const inLine = (r: Run) => r.status === 'queued' && r.line != null;

/** A project's queue, the next one first. */
export const queueOf = (runs: Run[], workspace: string) => runs.filter((r) => inLine(r) && r.workspace === workspace).sort((a, b) => a.line! - b.line!);

/** The same ids, with one of them at another place. */
export function moved(ids: string[], id: string, to: number) {
  const rest = ids.filter((x) => x !== id);
  return [...rest.slice(0, to), id, ...rest.slice(to)];
}
