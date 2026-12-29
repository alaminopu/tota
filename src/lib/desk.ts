import type { CalEvent, Desk, DeskItem, Level, Proposal, Run, WorkLevels } from './types';
import { isActive, listed as list, needsYou, plural } from './format';

export const dayKey = (at: number | Date) => new Date(at).toLocaleDateString('sv');
/** Noon, so moving by whole days never trips over a clock change. */
export const fromKey = (key: string) => new Date(`${key}T12:00:00`);
export const moveDay = (key: string, days: number) => {
  const d = fromKey(key);
  d.setDate(d.getDate() + days);
  return dayKey(d);
};
/** The seven days of the week a date is in, starting on Monday. */
export function weekOf(key: string) {
  const monday = moveDay(key, -((fromKey(key).getDay() + 6) % 7));
  return Array.from({ length: 7 }, (_, i) => moveDay(monday, i));
}
export const clock = (at: number) => new Date(at).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
export const greeting = (hour: number) => (hour < 5 ? 'Good evening' : hour < 12 ? 'Good morning' : hour < 18 ? 'Good afternoon' : 'Good evening');
export function span(ms: number) {
  const min = Math.max(1, Math.round(ms / 60_000));
  if (min < 60) return `${min} min`;
  const h = Math.floor(min / 60);
  return min % 60 ? `${h} h ${min % 60} min` : `${h} h`;
}

export const readyProposals = (r: Run) => (r.proposals ?? []).filter((p) => p.state === 'ready');

/** What to deal with first. Someone else waits for a reply or a review; a failure can wait. */
function rank(r: Run) {
  if (r.status === 'waiting') return r.gates.some((g) => g.kind !== 'plan') ? 0 : 1;
  if (readyProposals(r).some((p) => p.kind === 'slack_reply')) return 2;
  if (r.report?.verdict === 'changes') return 3;
  if (readyProposals(r).length) return 4;
  if (r.status === 'review') return 5;
  return 6;
}
export const sortNeeds = (runs: Run[]) => runs.map((r, i) => [r, i] as const).sort((a, b) => rank(a[0]) - rank(b[0]) || a[0].updatedAt - b[0].updatedAt || a[1] - b[1]).map(([r]) => r);

/** What the desk calls each kind of work, in the order it is shown. */
export const KINDS: { kind: DeskItem['kind']; name: string; action: string; /** None: it is only listed. */ level?: keyof WorkLevels }[] = [
  { kind: 'review', name: 'Waiting for your review', action: 'Review', level: 'reviews' },
  { kind: 'mention', name: 'Mentions', action: 'Look into it', level: 'mentions' },
  { kind: 'message', name: 'Slack messages', action: 'Look into it' },
  { kind: 'error', name: 'Errors in production', action: 'Plan a fix', level: 'errors' },
  { kind: 'pr', name: 'Your pull requests', action: 'Look into it', level: 'ownPrs' },
  { kind: 'issue', name: 'Your issues', action: 'Plan it', level: 'issues' },
];

/** The task for an item: the one started for it, or the one that made the pull request. */
export const taskOf = (i: DeskItem, runs: Run[]) => runs.find((r) => r.id === i.runId) ?? (i.kind === 'pr' || i.kind === 'open' ? runs.find((r) => r.pr?.url === i.url || (i.kind === 'open' && r.source?.url === i.url)) : undefined);

export type Whose = 'all' | 'mine' | 'team';
export type DeskGroup = { kind: DeskItem['kind']; name: string; items: DeskItem[] };
/** What others wait for you to review. It has a section of its own, so that no choice of list can hide it. */
export const reviewsFor = (desk: Pick<Desk, 'items'>, runs: Run[]) => deskGroups(desk.items.filter((i) => i.kind === 'review'), runs)[0]?.items ?? [];

/** The list for one choice, without the reviews. The team's is about pull requests only, from anyone in it, the user included. */
export function listFor(whose: Whose, desk: Pick<Desk, 'items' | 'open'>, runs: Run[]): DeskGroup[] {
  const fits = (i: DeskItem) => whose === 'all' || (whose === 'team' ? i.team : true);
  const open = whose === 'mine' ? [] : desk.open.filter((i) => fits(i) && isLeft(i, runs));
  return [...deskGroups(desk.items.filter((i) => i.kind !== 'review' && fits(i)), runs), ...(open.length ? [{ kind: 'open' as const, name: 'Open pull requests', items: open }] : [])];
}

const FAR = 9;
/** Not put away, and not already shown under a task that is busy or waiting for the user. */
function isLeft(i: DeskItem, runs: Run[]) {
  const run = taskOf(i, runs);
  return !i.dismissed && !(run && (isActive(run.status) || needsYou(run)));
}
export function deskGroups(items: DeskItem[], runs: Run[], hidden: Set<string> = new Set()) {
  const shown = items.filter((i) => !hidden.has(i.key) && isLeft(i, runs));
  return KINDS.map((k) => ({
    ...k,
    items: shown
      .filter((i) => i.kind === k.kind)
      .sort((a, b) => Number(!!a.viaTeam) - Number(!!b.viaTeam) || Number(!!a.runId) - Number(!!b.runId) || urgency(a) - urgency(b) || b.at - a.at),
  })).filter((g) => g.items.length > 0);
}
function urgency(i: DeskItem) {
  // Linear counts from urgent (1) to low (4), and 0 is "none".
  if (i.kind === 'issue' || i.kind === 'error') return i.priority || FAR;
  if (i.kind === 'pr') return i.checks === 'fail' || i.comments || i.review === 'CHANGES_REQUESTED' ? 0 : i.review === 'APPROVED' ? 1 : i.isDraft ? 3 : 2;
  return 0;
}

const PRIORITY = ['', 'Urgent', 'High', 'Medium', 'Low'];
/** An item's state in a word or two, and whether it is good or bad news. */
export function itemState(i: DeskItem): { text: string; tone: '' | 'coral' | 'sage' | 'amber' } | null {
  if (i.kind === 'issue' || i.kind === 'error') return i.priority ? { text: PRIORITY[i.priority] ?? '', tone: i.priority === 1 ? 'coral' : i.priority === 2 ? 'amber' : '' } : null;
  if (i.kind === 'mention' || i.kind === 'message') return null;
  if (i.checks === 'fail') return { text: 'Checks failed', tone: 'coral' };
  if (i.kind === 'review') return i.checks === 'pending' ? { text: 'Checks running', tone: '' } : null;
  if (i.comments) return { text: plural(i.comments, 'comment'), tone: 'amber' };
  if (i.review === 'CHANGES_REQUESTED') return { text: 'Changes requested', tone: 'amber' };
  if (i.isDraft) return { text: 'Draft', tone: '' };
  if (i.checks === 'pending') return { text: 'Checks running', tone: '' };
  if (i.review === 'APPROVED') return { text: 'Approved', tone: 'sage' };
  return { text: 'Awaiting review', tone: '' };
}

/** Timed events that matter now: the one going on, and the next one. */
export function aroundNow(events: CalEvent[], now: number) {
  const timed = events.filter((e) => !e.allDay);
  return { current: timed.find((e) => e.start <= now && e.end > now), next: timed.find((e) => e.start > now) };
}

const count = (n: number, one: string, many = `${one}s`) => (n === 1 ? `1 ${one}` : `${n} ${many}`);

export type BriefKind = 'needs' | 'working' | 'todo';
export type BriefPart = { kind: BriefKind; n: number; word: string; name: string };

const tally = (needs: Run[]) => ({
  reviews: needs.filter((r) => r.report && readyProposals(r).length).length,
  replies: needs.filter((r) => readyProposals(r).some((p) => p.kind === 'slack_reply')).length,
  changes: needs.filter((r) => r.status === 'review').length,
  asks: needs.filter((r) => r.status === 'waiting').length,
});

/** The same as `brief`, short enough to read at a glance. `name` says it in full. */
export function glance(needs: Run[], working: number, todo: number): BriefPart[] {
  const { reviews, replies, changes, asks } = tally(needs);
  const what = [
    asks && `${count(asks, 'task')} waiting for an answer`,
    reviews && `${count(reviews, 'review')} ready to post`,
    replies && `${count(replies, 'reply', 'replies')} ready to send`,
    changes && `${count(changes, 'change')} ready to look at`,
  ].filter(Boolean);
  const all: BriefPart[] = [
    { kind: 'needs', n: needs.length, word: needs.length === 1 ? 'needs you' : 'need you', name: what.join(', ') || `${count(needs.length, 'task')} to look at` },
    { kind: 'working', n: working, word: 'working', name: `${count(working, 'task')} in progress` },
    { kind: 'todo', n: todo, word: 'to do', name: `${count(todo, 'thing')} to do` },
  ];
  return all.filter((p) => p.n > 0);
}

/** The morning in one sentence. */
export function brief(needs: Run[], working: number, todo: number, meetings: number) {
  const { reviews, replies, changes, asks } = tally(needs);
  const ready = [
    reviews && count(reviews, 'review'),
    replies && count(replies, 'reply', 'replies'),
    changes && count(changes, 'change'),
  ].filter(Boolean) as string[];
  const out: string[] = [];
  if (ready.length) out.push(`${list(ready)} ready for you`);
  if (asks) out.push(`${count(asks, 'task')} waiting for an answer`);
  if (!out.length && working) out.push(`${count(working, 'task')} in progress, nothing waiting on you`);
  if (!out.length) out.push(todo ? `${count(todo, 'thing')} on your desk` : 'Nothing is waiting on you');
  if (meetings) out.push(`${count(meetings, 'meeting')} left today`);
  const text = out.join(', ');
  return `${text[0].toUpperCase()}${text.slice(1)}.`;
}

export const LEVELS: { value: Level; label: string }[] = [
  { value: 'off', label: 'Off' },
  { value: 'prepare', label: 'Prepare' },
  { value: 'do', label: 'Do it' },
];
/** What each level means, said for the exact kind of work. */
export const LEVEL_NOTES: Record<keyof WorkLevels, Record<Level, string>> = {
  reviews: {
    off: 'You start them yourself.',
    prepare: 'Writes the review. You post it.',
    do: 'Posts the review as a comment. Never approves for you.',
  },
  mentions: {
    off: 'You start them yourself.',
    prepare: 'Writes a reply. You send it.',
    do: 'Replies in the thread as the Tota bot.',
  },
  ownPrs: {
    off: 'You start them yourself.',
    prepare: 'Prepares fixes for failed checks and review comments. You push them.',
    do: 'Fixes and pushes. Never merges.',
  },
  errors: {
    off: 'You start them yourself.',
    prepare: 'Finds the cause and writes a plan. You approve it.',
    do: 'Opens a pull request with the fix. Asks before each command, never merges.',
  },
  issues: {
    off: 'You start them yourself.',
    prepare: 'Writes a plan. You approve it.',
    do: 'Does the issue and opens a pull request.',
  },
};

export const PROPOSALS: Record<Proposal['kind'], { name: string; send: string; sent: string }> = {
  slack_reply: { name: 'Reply in', send: 'Send reply', sent: 'Reply sent' },
  linear_issue: { name: 'New Linear issue in', send: 'Create issue', sent: 'Issue created' },
  jira_issue: { name: 'New Jira issue in', send: 'Create issue', sent: 'Issue created' },
  sentry_comment: { name: 'Comment on', send: 'Post comment', sent: 'Comment posted' },
  jira_comment: { name: 'Comment on', send: 'Post comment', sent: 'Comment posted' },
  linear_comment: { name: 'Comment on', send: 'Post comment', sent: 'Comment posted' },
  gitlab_issue: { name: 'New GitLab issue in', send: 'Create issue', sent: 'Issue created' },
  github_issue: { name: 'New GitHub issue in', send: 'Create issue', sent: 'Issue created' },
  pr_review: { name: 'Review of', send: 'Post review', sent: 'Review posted' },
};

/** How many things are on the desk without a task yet. */
export const todoCount = (desk: Desk | null) => desk?.items.filter((i) => !i.dismissed && !i.runId).length ?? 0;
