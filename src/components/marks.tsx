import React, { useId } from 'react';
import { FlaskConical, AlertTriangle, AtSign, CalendarCheck, CornerDownRight, ListTree, Ban, Bell, BookMarked, BookOpen, Bug, CheckCheck, CircleCheck, CircleDashed, CircleDot, CircleHelp, CirclePlus, CircleStop, CircleX, ClipboardCheck, ClipboardList, Coffee, Eye, FileCheck2, FileDiff, FileText, FileWarning, Flame, Folder, FolderCog, FolderSearch, FolderTree, Gauge, GitBranch, GitMerge, GitPullRequest, GitPullRequestClosed, GitPullRequestDraft, Hammer, Hourglass, ListChecks, ListOrdered, Link2, MessageSquareDot, MessageSquareReply, MessageSquareText, MessageSquareWarning, MonitorSmartphone, NotebookPen, Pause, Pencil, Play, Presentation, Plug, Rocket, SearchCheck, Search, SignalHigh, SignalLow, SignalMedium, Terminal, Trash2, Undo2, UploadCloud, Users, HeartHandshake, Wrench, type LucideIcon, Settings, Repeat, ScrollText } from 'lucide-react';
import type { DeskItem, PrTarget, Run } from '../lib/types';
import { itemState, type BriefKind, type BriefPart } from '../lib/desk';
import { baseName, isActive, plural, statusText } from '../lib/format';
import { prLabel } from '../lib/pr';

export type Tone = '' | 'blue' | 'sage' | 'amber' | 'coral' | 'violet';

const HUES: Tone[] = ['blue', 'violet', 'sage', 'amber', 'coral'];
/** A project keeps its color everywhere. */
export const hueOf = (path: string) => HUES[[...path].reduce((n, c) => (n * 31 + c.charCodeAt(0)) >>> 0, 7) % HUES.length];

/** A small fact with the icon that says what it is. Without text, the icon is all there is, so it carries the name. */
export function Bit({ icon: Icon, name, tone = '', children }: { icon?: LucideIcon; name: string; tone?: Tone; children?: React.ReactNode }) {
  const bare = children === undefined;
  return (
    <span className={`bit ${tone}`} title={name} {...(bare ? { role: 'img', 'aria-label': name } : {})}>
      {Icon && <Icon size={bare ? 14 : 12} aria-hidden />}
      {!bare && <span>{children}</span>}
    </span>
  );
}
export const Bits = ({ children, className = '' }: { children: React.ReactNode; className?: string }) => <span className={`bits ${className}`}>{children}</span>;

export const ProjectBit = ({ path }: { path: string }) => (
  <span className="bit" title={path}>
    <Folder size={12} className={`ink-${hueOf(path)}`} aria-hidden />
    <span>{baseName(path)}</span>
  </span>
);

/** Lines added and removed. */
export const Lines = ({ add, del }: { add: number; del: number }) =>
  add + del > 0 ? (
    <span className="bit lines" title={`${add} lines added, ${del} removed`}>
      <span className="plus">+{add}</span>
      <span className="minus">−{del}</span>
    </span>
  ) : null;

/** A button that is only an icon. The name is read out, and shown when the pointer rests on it. */
export function Act({ icon: Icon, name, tone = '', spin, className = '', ...rest }: { icon: LucideIcon; name: string; tone?: Tone; spin?: boolean; className?: string } & Omit<React.ButtonHTMLAttributes<HTMLButtonElement>, 'name'>) {
  return (
    <button type="button" className={`btn icon act ${tone} ${className}`} aria-label={name} title={name} {...rest}>
      <Icon size={15} className={spin ? 'spin' : ''} aria-hidden />
    </button>
  );
}

/** A section's title. Its color is the same wherever that kind of thing shows up. */
export const Head = ({ icon: Icon, tone = '', count, children }: { icon: LucideIcon; tone?: Tone; count?: number; children: React.ReactNode }) => (
  <h2 className="head">
    <Icon size={15} className={`ink-${tone || 'plain'}`} aria-hidden />
    {children}
    {count !== undefined && <span className="count">{count}</span>}
  </h2>
);

/** A longer explanation, out of the way until it is wanted. */
export function Hint({ about, children }: { about: string; children: React.ReactNode }) {
  const id = useId();
  return (
    <span className="hint">
      <button type="button" aria-label={`About ${about}`} aria-describedby={id}>
        <CircleHelp size={13} aria-hidden />
      </button>
      <span className="hint-box" role="tooltip" id={id}>
        {children}
      </span>
    </span>
  );
}

// ---- what a task is up to ----------------------------------------------------------

type Mark = { icon: LucideIcon | null; tone: Tone; /** Shown next to the icon, where the icon alone would leave a question. */ short?: string };
const GATE_MARKS: Record<string, Mark> = {
  plan: { icon: ClipboardList, tone: 'violet', short: 'Plan' },
  question: { icon: CircleHelp, tone: 'amber', short: 'Question' },
  command: { icon: Terminal, tone: 'amber', short: 'Command' },
  path: { icon: FileWarning, tone: 'coral', short: 'Sensitive' },
  setting: { icon: Settings, tone: 'blue', short: 'Setting' },
  steps: { icon: Gauge, tone: 'amber', short: 'Limit' },
  tool: { icon: Plug, tone: 'amber', short: 'Tool' },
  pr: { icon: GitPullRequest, tone: 'sage', short: 'Pull request' },
  thread: { icon: ListTree, tone: 'violet', short: 'Thread' },
  day: { icon: CalendarCheck, tone: 'blue', short: 'Start' },
};
const SEND_MARKS: Record<string, Mark> = {
  slack_reply: { icon: MessageSquareReply, tone: 'violet', short: 'Reply' },
  pr_review: { icon: SearchCheck, tone: 'sage', short: 'Review' },
};

export function markOf(r: Run): Mark {
  if (r.status === 'queued') return r.line != null ? { icon: ListOrdered, tone: 'violet' } : { icon: Hourglass, tone: 'blue' };
  if (r.status === 'running') return { icon: null, tone: 'blue' };
  if (r.status === 'waiting') return GATE_MARKS[r.gates[0]?.kind] ?? { icon: MessageSquareDot, tone: 'amber', short: 'Answer' };
  if (r.status === 'review') return { icon: FileDiff, tone: 'blue', short: 'Changes' };
  if (r.status === 'error') return { icon: CircleX, tone: 'coral' };
  if (r.status === 'stopped') return { icon: CircleStop, tone: '' };
  const ready = r.proposals?.find((p) => p.state === 'ready');
  if (ready) return SEND_MARKS[ready.kind] ?? (ready.kind.endsWith('_comment') ? { icon: MessageSquareText, tone: 'violet', short: 'Comment' } : { icon: CirclePlus, tone: 'amber', short: 'Issue' });
  if (r.outcome === 'pr') {
    const short = r.pr?.number ? prLabel(r.pr.url, r.pr.number) : undefined;
    if (r.pr?.state === 'MERGED') return { icon: GitMerge, tone: 'violet', short };
    if (r.pr?.state === 'CLOSED') return { icon: GitPullRequestClosed, tone: 'coral', short };
    return { icon: GitPullRequest, tone: r.pr?.checks === 'fail' ? 'coral' : 'sage', short };
  }
  if (r.outcome === 'applied') return { icon: FileCheck2, tone: 'sage' };
  if (r.outcome === 'discarded') return { icon: Undo2, tone: '' };
  return { icon: CircleCheck, tone: 'sage' };
}

export function StatusTag({ run }: { run: Run }) {
  const { icon: Icon, tone, short } = markOf(run);
  const name = `${statusText(run)}${run.pr?.checks === 'fail' && !isActive(run.status) ? ', checks failed' : ''}`;
  return (
    <span className={`tag mark ${tone} ${short ? '' : 'bare'}`} role="img" aria-label={name} title={name}>
      {Icon ? <Icon size={14} aria-hidden /> : <span className="spinner" />}
      {short && <span key={name}>{short}</span>}
    </span>
  );
}

/** Where an item in another tool stands. */
export function ItemMark({ item: i }: { item: DeskItem }) {
  const state = itemState(i);
  if (!state) return null;
  const [Icon, short]: [LucideIcon, string?] =
    i.kind === 'issue' || i.kind === 'error'
      ? [[SignalLow, Flame, SignalHigh, SignalMedium, SignalLow][i.priority] ?? SignalLow]
      : i.checks === 'fail' ? [CircleX]
      : i.kind === 'pr' && i.comments ? [MessageSquareText, String(i.comments)]
      : state.text === 'Changes requested' ? [MessageSquareWarning]
      : state.text === 'Draft' ? [GitPullRequestDraft]
      : state.text === 'Checks running' ? [CircleDashed]
      : state.text === 'Approved' ? [CircleCheck]
      : [Eye];
  return (
    <span className={`tag mark ${state.tone} ${short ? '' : 'bare'}`} role="img" aria-label={state.text} title={state.text}>
      <Icon size={14} aria-hidden />
      {short && <span>{short}</span>}
    </span>
  );
}

// ---- the day at a glance -------------------------------------------------------------

const BRIEF: Record<BriefKind, { icon: LucideIcon; tone: Tone }> = {
  needs: { icon: Bell, tone: 'amber' },
  working: { icon: Rocket, tone: 'blue' },
  todo: { icon: CircleDot, tone: '' },
};
/** What waits, as numbers. A screen reader hears each of them with its name. `text` is for a day with nothing. */
export function Glance({ parts, text }: { parts: BriefPart[]; text: string }) {
  if (parts.length === 0)
    return (
      <span className="glance">
        <span className="bit sage"><Coffee size={15} aria-hidden /><span>{text}</span></span>
      </span>
    );
  return (
    <span className="glance" role="img" aria-label={parts.map((p) => p.name).join(', ')}>
      {parts.map((p) => {
        const { icon: Icon, tone } = BRIEF[p.kind];
        return (
          <span key={p.kind} className={`tag mark ${tone}`} title={p.name}>
            <Icon size={14} aria-hidden />
            <span>{p.n} {p.word}</span>
          </span>
        );
      })}
    </span>
  );
}

// ---- what an agent did, and what was decided ------------------------------------------

export const TOOL_ICONS: Record<string, LucideIcon> = {
  read: Eye, write: FileText, edit: Pencil, bash: Terminal, grep: Search, find: FolderSearch, ls: FolderTree, git_read: GitBranch, pr_read: GitPullRequest, github: GitPullRequest, setup: Hammer,
  submit_evidence: ClipboardCheck, submit_review: SearchCheck, submit_parts: ListChecks, submit_verdict: SearchCheck, show_bug: Bug, check: FlaskConical, propose: MessageSquareReply, serve: Play, look: MonitorSmartphone, show_page: Presentation, save_project_notes: BookMarked, open_pull_request: GitPullRequest, threads: ListTree, your_day: CalendarCheck, tota_settings: Settings, tota_routines: Repeat, tota_rules: ScrollText, tota_projects: FolderCog, tota_tasks: ListOrdered, tota_connections: Plug,
};

const ACTION_MARKS: Record<string, [LucideIcon, Tone]> = {
  thread: [ListTree, 'violet'], day: [CalendarCheck, 'blue'], setting: [Settings, 'blue'], plan: [ClipboardList, 'violet'], command: [Terminal, 'amber'], sensitive_path: [FileWarning, 'coral'], project_notes: [NotebookPen, 'blue'], step_limit: [Gauge, 'amber'], question: [CircleHelp, 'amber'], prompt: [MessageSquareDot, 'amber'],
  apply: [FileCheck2, 'sage'], push: [UploadCloud, 'blue'], open_pr: [GitPullRequest, 'sage'], update_pr: [GitPullRequest, 'blue'], merge: [GitMerge, 'violet'],
  look_after: [HeartHandshake, 'sage'], look_after_off: [HeartHandshake, ''], answer_comments: [MessageSquareReply, 'sage'],
  autopilot_fix: [Wrench, 'amber'], autopilot_stopped: [Ban, 'coral'], post_review: [SearchCheck, 'sage'], report_back: [Link2, 'blue'], slack_reply: [MessageSquareReply, 'violet'],
  linear_issue: [CirclePlus, 'amber'], jira_issue: [CirclePlus, 'amber'], github_issue: [CirclePlus, 'amber'], gitlab_issue: [CirclePlus, 'amber'],
  linear_comment: [MessageSquareText, 'violet'], jira_comment: [MessageSquareText, 'violet'], sentry_comment: [MessageSquareText, 'violet'], github_comment: [MessageSquareText, 'violet'],
  discard: [Trash2, ''], pause_all: [Pause, 'coral'], resume_all: [Play, 'sage'],
};
export function ActionIcon({ action }: { action: string }) {
  const [Icon, tone] = ACTION_MARKS[action] ?? [BookOpen, ''];
  return (
    <span className={`spot ${tone}`} aria-hidden>
      <Icon size={13} />
    </span>
  );
}

export const HEADS = { needs: Bell, done: CheckCheck, mention: AtSign, error: Bug };

/** Where a pull request goes, and the earlier commits it brings along. */
export function Going({ to, from }: { to: PrTarget; from?: string | null }) {
  const n = to.commits.length;
  return (
    <div className="going">
      <Bit icon={GitPullRequest} tone="sage" name="Into">{to.base}</Bit>
      {n > 0 && (
        <details>
          <summary>
            <AlertTriangle size={13} className="ink-amber" />
            Also includes {plural(n, 'earlier commit')} of yours{from && from !== to.base ? ` from ${from}` : ''}
          </summary>
          <ul>
            {to.commits.slice(0, 20).map((c, i) => <li key={i}>{c}</li>)}
            {n > 20 && <li>and {n - 20} more</li>}
          </ul>
        </details>
      )}
    </div>
  );
}

/** The task this one was started from. Opens it when it is still there. */
export function Under({ title, onOpen }: { title: string; onOpen: () => void }) {
  return (
    <button className="bit under" title={`Sub-thread of ${title}. Open that one`} onClick={onOpen}>
      <CornerDownRight size={12} aria-hidden />
      <span>{title}</span>
    </button>
  );
}
