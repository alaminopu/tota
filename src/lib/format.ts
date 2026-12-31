import { prLabel } from './pr';
import type { Kind, Run, Status } from './types';

export function timeAgo(ts: number): string {
  const min = Math.floor((Date.now() - ts) / 60_000);
  if (min < 1) return 'just now';
  if (min < 60) return `${min}m ago`;
  if (min < 1440) return `${Math.floor(min / 60)}h ago`;
  const days = Math.floor(min / 1440);
  return days < 30 ? `${days}d ago` : new Date(ts).toLocaleDateString();
}

/** Next to other small facts, where every word counts. The exact time is in the tooltip. */
export function agoShort(ts: number) {
  const days = Math.floor((Date.now() - ts) / 86_400_000);
  if (days >= 365) return `${Math.floor(days / 365)}y`;
  if (days >= 30) return `${Math.floor(days / 30)}mo`;
  return timeAgo(ts).replace(' ago', '').replace('just now', 'now');
}
export const fullTime = (ts: number) =>
  new Date(ts).toLocaleString([], { weekday: 'short', day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit', ...(new Date(ts).getFullYear() === new Date().getFullYear() ? {} : { year: 'numeric' }) });

export const money = (n: number) => (n > 0 && n < 0.01 ? '<$0.01' : `$${n.toFixed(2)}`);
/** One, two and three. */
export const listed = (parts: string[]) => (parts.length < 2 ? parts.join('') : `${parts.slice(0, -1).join(', ')} and ${parts[parts.length - 1]}`);
export const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`;
export const baseName = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() ?? p;
export const modeName: Record<Kind, string> = { code: 'Code', review: 'Review', ask: 'Ask', research: 'Research' };
export const kindOf = (r: Pick<Run, 'mode' | 'research'>): Kind => (r.research ? 'research' : r.mode);

export const isActive = (s: Status) => s === 'queued' || s === 'running' || s === 'waiting';
/** Decisions count until they are made. A failure is only news, so it counts until it is seen. */
export const needsYou = (r: Run) => !r.archived && wants(r);
const wants = (r: Run) => r.status === 'waiting' || r.status === 'review' || (r.status === 'error' && !r.seen) || (!isActive(r.status) && !!waitingToSend(r));
const waitingToSend = (r: Run) => r.proposals?.find((p) => p.state === 'ready');
const READY: Record<string, string> = { slack_reply: 'Reply ready', linear_comment: 'Comment ready', jira_comment: 'Comment ready', sentry_comment: 'Comment ready', pr_review: 'Review ready' };

const GATES: Record<string, string> = {
  plan: 'Plan to approve',
  question: 'Has a question',
  day: 'Wants to start work',
  command: 'Wants to run a command',
  path: 'Wants to edit a sensitive file',
  steps: 'Reached its step limit',
  tool: 'Wants to use a tool',
  pr: 'Pull request to approve',
  thread: 'Wants to use another thread',
};

export function statusText(r: Run): string {
  switch (r.status) {
    case 'queued':
      return r.line != null ? 'In the queue' : 'Queued';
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
      const ready = waitingToSend(r);
      if (ready) return READY[ready.kind] ?? 'Issue ready';
      if (r.outcome === 'pr') {
        if (r.pr?.state === 'MERGED') return 'Merged';
        if (r.pr?.state === 'CLOSED') return 'PR closed';
        return r.pr?.number ? `${prLabel(r.pr.url, r.pr.number)} open` : 'PR open';
      }
      if (r.outcome === 'applied') return 'Applied';
      if (r.outcome === 'discarded') return 'Discarded';
      return 'Done';
  }
}

/** Whether the task works in its own copy and may change it. */
export const canEdit = (r: Pick<Run, 'mode' | 'allowEdits' | 'worktree'>) => r.allowEdits ?? (r.mode === 'code' || !!r.worktree);

/** The audit log's actions, as a person would say them. */
export const ACTIONS: Record<string, string> = {
  thread: 'Thread', setting: 'Setting', plan: 'Plan', command: 'Command', sensitive_path: 'Sensitive file', project_notes: 'How to run it', step_limit: 'Step limit', question: 'Question', prompt: 'Prompt', apply: 'Applied',
  push: 'Pushed', open_pr: 'Opened PR', update_pr: 'Updated PR', merge: 'Merged PR', autopilot_fix: 'Fixing failed checks', autopilot_stopped: 'Waits for you', look_after: 'Looking after PR', look_after_off: 'Stopped looking after PR', answer_comments: 'Answered reviewers', post_review: 'Posted review', report_back: 'Posted link', slack_reply: 'Slack reply',
  linear_issue: 'Linear issue', linear_comment: 'Linear comment', jira_issue: 'Jira issue', jira_comment: 'Jira comment', github_issue: 'GitHub issue', github_comment: 'GitHub comment', gitlab_issue: 'GitLab issue', sentry_comment: 'Sentry comment', discard: 'Discarded', pause_all: 'Paused all', resume_all: 'Resumed',
};

/** File names, with as much of the folder as it takes to tell them apart. */
export function shortNames(paths: string[]): Map<string, string> {
  const tail = (p: string, n: number) => p.split('/').slice(-n).join('/');
  return new Map(
    paths.map((p) => {
      let n = 1;
      while (n < p.split('/').length && paths.some((o) => o !== p && tail(o, n) === tail(p, n))) n++;
      return [p, tail(p, n)];
    }),
  );
}

/** An address in a few words, such as "PR #212 in storefront". Nothing when it is not one. */
export function linkName(url: string): string | null {
  const m = /^https:\/\/[^/\s]+\/(\S+?)(?:\/-)?\/(pull|merge_requests|issues)\/(\d+)\S*$/.exec(url);
  if (m) return `${{ pull: 'PR #', merge_requests: 'MR !', issues: 'Issue #' }[m[2]]}${m[3]} in ${m[1].split('/').pop()}`;
  const host = /^https:\/\/([^/\s]+)\S*$/.exec(url)?.[1];
  return host ?? null;
}
