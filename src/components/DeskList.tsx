import React, { useRef, useState } from 'react';
import { AtSign, Bug, CircleDashed, CircleDot, ClipboardList, Clock, ExternalLink, GitPullRequest, GitPullRequestArrow, LoaderCircle, MessageSquareReply, MessagesSquare, SearchCheck, Telescope, User, Users, Wrench, X } from 'lucide-react';
import type { Desk, DeskItem } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { KINDS, listFor, reviewsFor, taskOf, type DeskGroup } from '../lib/desk';
import { agoShort, fullTime, isActive } from '../lib/format';
import { reviewRequest } from '../lib/inbox';
import { homeOf } from '../lib/projects';
import { ProjectPicker } from './Automation';
import { isPr } from '../lib/pr';
import Logo from './Logo';
import { Act, Bit, Bits, Head, ItemMark, Lines, ProjectBit } from './marks';
import { Rich, useWhose, WhosePicker } from './Whose';
import type { PrPageOf } from './PullRequest';
import { leave, openLink, StatusTag } from './ui';

const ICONS = { review: SearchCheck, mention: AtSign, message: MessagesSquare, pr: GitPullRequest, GitPullRequestArrow, issue: CircleDot, error: Bug, open: GitPullRequestArrow };
const TONES = { review: 'sage', mention: 'violet', message: 'violet', pr: 'blue', issue: 'amber', error: 'coral', open: 'sage' } as const;
/** What handing it over does. */
const GO = { review: SearchCheck, mention: Telescope, message: Telescope, pr: Wrench, issue: ClipboardList, error: Wrench, open: SearchCheck };
export const SERVICES = { github: 'GitHub', gitlab: 'GitLab', linear: 'Linear', jira: 'Jira', sentry: 'Sentry', slack: 'Slack' };
const FEW = 5;

type OnPr = (pr: PrPageOf) => void;

/** The user's own work in every tool, across all projects. */
export default function DeskList({ tota, desk: whole, planned = [], onOpen, onPr }: { tota: Tota; desk: Desk; /** Keys of what the plan above already shows. */ planned?: string[]; onOpen: (id: string) => void; onPr: OnPr }) {
  const [all, setAll] = useState<string[]>([]);
  const desk = { ...whole, items: whole.items.filter((i) => !planned.includes(i.key)) };
  const [whose, setWhose] = useWhose('desk');
  const any = listFor('all', desk, tota.runs).length > 0;
  const groups = listFor(whose, desk, tota.runs);
  const many = new Set([...desk.items, ...desk.open].map((i) => i.workspace)).size > 1;
  const reviews = reviewsFor(desk, tota.runs);
  const section = (g: DeskGroup) => {
    const shown = all.includes(g.kind) ? g.items : g.items.slice(0, FEW);
    return (
      <div className="group desk-group" key={g.kind}>
        <Head icon={ICONS[g.kind]} tone={TONES[g.kind]} count={g.items.length}>{g.name}</Head>
        {shown.map((i) => (
          <DeskRow key={i.key} item={i} tota={tota} onOpen={onOpen} onPr={onPr} showRepo={many} />
        ))}
        {shown.length < g.items.length && (
          <button className="show-more" onClick={() => setAll([...all, g.kind])}>
            Show {g.items.length - shown.length} more
          </button>
        )}
      </div>
    );
  };
  return (
    <>
      {reviews.length > 0 && section({ kind: 'review', name: 'Waiting for your review', items: reviews })}
      {any && (
        <div className="desk-bar">
          <h2>To do</h2>
          <WhosePicker label="Whose work" value={whose} onChange={setWhose} />
        </div>
      )}
      {any && groups.length === 0 && <div className="line dim"><span>{whose === 'mine' ? 'Nothing of your own to do.' : <Rich text={desk.teamNote || 'Your team has no open pull requests.'} />}</span></div>}
      {whose === 'team' && groups.length > 0 && desk.teamNote && <div className="line dim"><span><Rich text={desk.teamNote} /></span></div>}
      {groups.map(section)}
      {desk.errors.map((e) => (
        <p key={e.source} className="desk-failed">
          <span className="minus">{SERVICES[e.source]} could not be checked.</span> {e.message}
        </p>
      ))}
    </>
  );
}

/** Pull requests can be read here. Everything else opens where it lives. */
const readable = (i: DeskItem, tota: Tota) => !taskOf(i, tota.runs) && !!i.workspace && isPr(i.url);

/** A pull request, to be read here before anything is started for it. */
export const prPage = (i: Pick<DeskItem, 'url' | 'workspace' | 'title' | 'source' | 'key'> & { kind: string }): PrPageOf => ({
  url: i.url, workspace: i.workspace, title: i.title, label: i.source.label,
  start: () => (i.kind === 'review' ? api.startDeskItem(i.key) : api.start({ ...reviewRequest(i.source.id, i.title, i.url), workspace: i.workspace })),
});

export function openItem(i: DeskItem, tota: Tota, onOpen: (id: string) => void, onPr: OnPr) {
  const run = taskOf(i, tota.runs);
  if (run) onOpen(run.id);
  else if (readable(i, tota)) onPr(prPage(i));
  else if (i.url) openLink(i.url);
}

export function DeskRow({ item: i, tota, onOpen, onPr, showRepo, lead, why }: { /** Its place in the plan, and the reason for it. */ lead?: React.ReactNode; why?: string; item: DeskItem; tota: Tota; onOpen: (id: string) => void; onPr: OnPr; showRepo: boolean }) {
  const [busy, setBusy] = useState(false);
  const row = useRef<HTMLDivElement>(null);
  const run = taskOf(i, tota.runs);
  const homeless = !i.workspace && tota.config!.recentWorkspaces.length > 0;
  const here = readable(i, tota);
  const open = () => openItem(i, tota, onOpen, onPr);

  const start = async () => {
    setBusy(true);
    await tota.attempt(() => (i.kind === 'open' ? api.start({ ...reviewRequest(i.source.id, i.title, i.url), workspace: i.workspace }) : api.startDeskItem(i.key)), 'Started. You will find it under In progress');
    setBusy(false);
  };
  return (
    <div className="desk-row" ref={row}>
      {lead}
      <Logo id={i.source.kind} name={i.source.kind} size={30} />
      <button className="desk-main" onClick={open} title={run ? 'Open the task' : here ? 'Read the changes' : `Open in ${SERVICES[i.source.kind as keyof typeof SERVICES] ?? 'your browser'}`}>
        <span className="run-title">
          {i.title}
          {!run && !here && i.url && <ExternalLink size={12} className="desk-out" />}
        </span>
        {why && <span className="step-why">{why}</span>}
        <Bits className="run-meta">
          <Bit name={SERVICES[i.source.kind as keyof typeof SERVICES] ?? i.source.kind}>{i.source.label}</Bit>
          {showRepo && i.workspace && <ProjectBit path={i.workspace} />}
          {i.kind !== 'pr' && i.who && <Bit icon={User} name="From">{i.who}</Bit>}
          {i.viaTeam && <Bit icon={Users} name="Asked of">your team</Bit>}
          {(i.kind === 'issue' || i.kind === 'error') && i.state && <Bit icon={CircleDashed} name="State">{i.state}</Bit>}
          <Lines add={i.additions} del={i.deletions} />
          <Bit icon={Clock} name={fullTime(i.at)}>{agoShort(i.at)}</Bit>
        </Bits>
        {i.held && !run && !homeless && <span className="desk-held">{i.held}</span>}
      </button>
      {(!run || i.kind === 'pr') && <ItemMark item={i} />}
      {!!i.comments && i.checks !== 'fail' && i.workspace && !(run && isActive(run.status)) ? (
        <Act icon={busy ? LoaderCircle : MessageSquareReply} spin={busy} name={busy ? 'Starting…' : 'Answer the comments'} tone="violet" disabled={busy} onClick={() => void start()} />
      ) : run && i.kind === 'pr' && run.id !== i.runId ? null : run ? (
        <button onClick={() => onOpen(run.id)}>
          <StatusTag run={run} />
        </button>
      ) : homeless ? (
        <ProjectPicker tota={tota} home={homeOf(tota.config!.desk.projects, i.source.kind, i.source.label)} label={`Project for ${i.source.label}`} />
      ) : (i.kind !== 'pr' || i.checks === 'fail') && (
        <Act icon={busy ? LoaderCircle : GO[i.kind]} spin={busy} name={busy ? 'Starting…' : KINDS.find((k) => k.kind === i.kind)?.action ?? 'Review'} tone={TONES[i.kind]} disabled={busy} onClick={() => void start()} />
      )}
      {i.kind !== 'open' && <button
        className="desk-away"
        aria-label={`Put away ${i.title}`}
        title="Put away until something new happens"
        onClick={() => void leave([row.current!], () => tota.attempt(() => api.dismissDeskItem(i.key, true)))}
      >
        <X size={13} />
      </button>}
    </div>
  );
}
