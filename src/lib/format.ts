import type { Mode, Run, Status } from './types';

export function timeAgo(ts: number): string {
  const min = Math.floor((Date.now() - ts) / 60_000);
  if (min < 1) return 'just now';
  if (min < 60) return `${min}m ago`;
  if (min < 1440) return `${Math.floor(min / 60)}h ago`;
  const days = Math.floor(min / 1440);
  return days < 30 ? `${days}d ago` : new Date(ts).toLocaleDateString();
}

export const money = (n: number) => (n > 0 && n < 0.01 ? '<$0.01' : `$${n.toFixed(2)}`);
export const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`;
export const baseName = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;
export const modeName: Record<Mode, string> = { code: 'Code', review: 'Review', ask: 'Ask' };

export const isActive = (s: Status) => s === 'queued' || s === 'running' || s === 'waiting';
/** Decisions count until they are made. A failure is only news, so it counts until it is seen. */
export const needsYou = (r: Run) => r.status === 'waiting' || r.status === 'review' || (r.status === 'error' && !r.seen);

const GATES: Record<string, string> = {
  plan: 'Plan to approve',
  question: 'Has a question',
  command: 'Wants to run a command',
  path: 'Wants to edit a sensitive file',
  steps: 'Reached its step limit',
};

export function statusText(r: Run): string {
  switch (r.status) {
    case 'queued':
      return 'Queued';
    case 'running':
      return 'Working';
    case 'waiting':
      return GATES[r.gates[0]?.kind] ?? 'Needs an answer';
    case 'review':
      return 'Ready to review';
    case 'error':
      return 'Failed';
    case 'stopped':
      return 'Stopped';
    case 'done':
      if (r.outcome === 'pr') {
        if (r.pr?.state === 'MERGED') return 'Merged';
        if (r.pr?.state === 'CLOSED') return 'PR closed';
        return r.pr?.number ? `PR #${r.pr.number} open` : 'PR open';
      }
      if (r.outcome === 'applied') return 'Applied';
      if (r.outcome === 'discarded') return 'Discarded';
      return 'Done';
  }
}

export function statusTone(r: Run): string {
  if (r.status === 'waiting' || r.status === 'review') return 'amber';
  if (r.status === 'error' || r.pr?.checks === 'fail') return 'coral';
  if (r.status === 'running' || r.status === 'queued') return 'blue';
  if (r.status === 'done' && r.outcome !== 'discarded') return 'sage';
  return '';
}

/** Whether the task works in its own copy and may change it. */
export const canEdit = (r: Pick<Run, 'mode' | 'allowEdits' | 'worktree'>) => r.allowEdits ?? (r.mode === 'code' || !!r.worktree);
