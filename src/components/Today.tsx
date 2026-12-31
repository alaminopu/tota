import React, { useEffect, useRef, useState } from 'react';
import { Archive, ArchiveRestore, Bell, CheckCheck, ChevronRight, Coins, Compass, CornerDownRight, FileDiff, FilePen, FolderCog, GitBranch, History, KeyRound, ListTree, Rocket, SearchCheck, Sparkles, Trash2 } from 'lucide-react';
import type { Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { agentReady, CLAUDE_CODE, usesClaudeCode } from '../lib/agent';
import { api } from '../lib/api';
import { agoShort, fullTime, isActive, kindOf, money, plural } from '../lib/format';
import { brief, dayKey, glance, fromKey, greeting, todoCount } from '../lib/desk';
import { nested, settled } from '../lib/tasks';
import { useWork, type Work } from '../lib/work';
import { useDay, useSeen } from '../lib/useTota';
import { AutomationCard } from './Automation';
import Brief from './Brief';
import DayPlan, { PlanButton } from './DayPlan';
import DayStrip from './DayStrip';
import DeskList from './DeskList';
import Logo from './Logo';
import NeedBody, { hasMore } from './NeedBody';
import { Bit, Bits, Glance, Head, Lines, ProjectBit } from './marks';
import PastDay, { PastBrief } from './PastDay';
import type { PrPageOf } from './PullRequest';
import { PickedOne, ReviewKeys, usePicked, useReview } from './Review';
import Queue from './Queue';
import Schedule, { useNow } from './Schedule';
import { SharedNotice } from './Shared';
import { Empty, Menu, ModeIcon, Reveal, StatusTag, Tile, type MenuItem } from './ui';

const LATER = 'tota-automation-later';

/** A click opens the task. With `onFold`, the arrow shows what it needs right here instead. */
export function RunRow({ run, tota, onOpen, onFold, showRepo, showCost, open, depth = 0 }: { run: Run; tota: Tota; onOpen: (id: string) => void; onFold?: () => void; /** Shown below its parent, this many levels in. */ depth?: number; showRepo?: boolean; showCost?: boolean; open?: boolean }) {
  const parent = run.parent && tota.runs?.find((r) => r.id === run.parent);
  return (
    <div className={`run-line ${depth ? `sub depth-${Math.min(depth, 3)}` : ''}`}>
      <button className="run-row" onClick={() => onOpen(run.id)}>
        <ModeIcon mode={kindOf(run)} />
        <span className="run-main">
          <span className="run-title">{run.title}</span>
          <Bits className="run-meta">
            {showRepo && <ProjectBit path={run.workspace} />}
            {parent && !depth && <Bit icon={CornerDownRight} tone="violet" name={`Sub-thread of ${parent.title}`}>{parent.title}</Bit>}
            {run.source?.label && (
              <span className="bit" title={`From ${run.source.label}`}>
                <Logo id={run.source.kind} name={run.source.kind} size={14} />
                <span>{run.source.label}</span>
              </span>
            )}
            {run.filesChanged > 0 && <Bit icon={FileDiff} name={plural(run.filesChanged, 'changed file')}>{run.filesChanged}</Bit>}
            <Lines add={run.additions} del={run.deletions} />
            {showCost && run.costUsd > 0 && <Bit icon={Coins} name="Cost">{money(run.costUsd)}</Bit>}
          </Bits>
        </span>
        <StatusTag run={run} />
        <time className="run-time" title={fullTime(run.updatedAt)}>{agoShort(run.updatedAt)}</time>
        {onFold ? <span className="run-chev-gap" /> : <ChevronRight size={15} className="run-chev" />}
      </button>
      {onFold && (
        <button className="run-fold" aria-expanded={!!open} aria-label={`${open ? 'Hide' : 'Show'} what ${run.title} needs`} title={open ? 'Hide' : 'Show here'} onClick={onFold}>
          <ChevronRight size={15} className={`run-chev fold ${open ? 'open' : ''}`} />
        </button>
      )}
      {!isActive(run.status) && <Menu label={`More for ${run.title}`} items={putAway(run, tota)} />}
    </div>
  );
}

/** What can be done with a task that is not running. */
export function putAway(run: Run, tota: Tota, then?: () => void): MenuItem[] {
  const items: MenuItem[] = [];
  if (run.archived) items.push({ label: 'Put back', icon: <ArchiveRestore size={14} />, run: () => void tota.attempt(() => api.archive([run.id], false), 'Put back') });
  // What still waits for a decision must not go out of sight.
  else if (settled(run))
    items.push({
      label: 'Archive',
      icon: <Archive size={14} />,
      run: () =>
        void tota.attempt(async () => {
          await api.archive([run.id], true);
          then?.();
        }, 'Archived. You find it under Activity'),
    });
  items.push(
    {
      label: 'Delete task',
      icon: <Trash2 size={14} />,
      danger: true,
      confirm: run.status === 'review' ? 'Delete task and its changes?' : 'Delete for good?',
      run: () =>
        void tota.attempt(async () => {
          await api.remove(run.id);
          then?.();
        }),
    },
  );
  return items;
}

export default function Today({
  tota,
  onOpen,
  onSettings,
  onCalendar,
  onPr,
  onAll,
  onShared,
}: {
  tota: Tota;
  onOpen: (id: string) => void;
  onShared: (path: string) => void;
  onSettings: () => void;
  onCalendar: () => void;
  onAll: () => void;
  onPr: (pr: PrPageOf) => void;
}) {
  const now = useNow();
  const today = dayKey(now);
  const [picked, setPicked] = useState<string | null>(null);
  const day = picked ?? today;
  const onDay = (key: string) => setPicked(key === dayKey(Date.now()) ? null : key);
  const data = useDay(day, tota.secrets.calendar);
  const work = useWork(tota);
  const ready = !!tota.pi && !!tota.config && agentReady(tota.pi, tota.config);
  const meetings = (data.day?.events ?? []).filter((e) => !e.allDay && e.start > now).length;

  return (
    <section>
      <header className="page-head day-head">
        <div>
          <h1>{day === today ? greeting(new Date(now).getHours()) : fromKey(day).toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'long' })}</h1>
          <div className="page-sub">
            {day === today ? (
              <>
                <Glance parts={glance(work.needs, work.working.length, todoCount(work.desk))} text={brief(work.needs, work.working.length, todoCount(work.desk), meetings)} />
                {ready && !work.desk?.plan && work.needs.length + todoCount(work.desk) > 1 && <PlanButton tota={tota} onOpen={onOpen} />}
              </>
            ) : day < today ? <PastBrief day={data.day} all={tota.runs} /> : 'Not here yet.'}
          </div>
        </div>
        <DayStrip day={day} today={today} runs={tota.runs} onDay={onDay} />
      </header>
      <div className="day-grid" key={day}>
        <Schedule events={data.day?.events ?? null} error={data.day?.calendarError} live={day === today} connected={tota.secrets.calendar} onConnect={onCalendar} />
        <div className="day-main">
          {day === today ? <Board tota={tota} work={work} onOpen={onOpen} onSettings={onSettings} onPr={onPr} onAll={onAll} onShared={onShared} /> : <PastDay tota={tota} day={data.day} past={day < today} onOpen={onOpen} />}
        </div>
      </div>
    </section>
  );
}

/** What waits, what is going on and what there is to do, everywhere or in one project. */
export function Board({
  tota,
  work,
  project,
  onOpen,
  onSettings,
  onPr,
  onAll,
  onShared,
}: {
  tota: Tota;
  /** Shows what a project shares. */
  onShared: (path: string) => void;
  work: Work;
  project?: string;
  onOpen: (id: string) => void;
  onSettings: () => void;
  onPr: (pr: PrPageOf) => void;
  /** Opens the list of every task. */
  onAll?: () => void;
}) {
  const { pi } = tota;
  const { desk, runs } = work;
  // What the plan shows has its place there already.
  const planned = project ? [] : (desk?.plan?.steps.map((s) => s.key) ?? []);
  const [needs, working] = [work.needs, work.working].map((all) => all.filter((r) => !planned.includes(r.id)));
  const [later, setLater] = useState(() => localStorage.getItem(LATER) === 'yes');
  const ws = tota.workspace?.exists && (!project || tota.workspace.path === project) ? tota.workspace : null;
  const many = !project && new Set(runs.map((r) => r.workspace)).size > 1;
  const setup = pi && !agentReady(pi, tota.config);
  // The user is signed in there already, so one click is enough.
  const claude = !!pi?.binaryPath && !pi.outdated && pi.claudeCode.signedIn && !usesClaudeCode(tota.config!);
  const done = project ? work.rest.slice(0, 5) : work.finished;
  const start = (prompt: string, title: string, mode: 'review' | 'ask') =>
    tota.attempt(async () => onOpen((await api.start({ prompt, title, mode, workspace: ws!.path })).id));
  const box = useRef<HTMLDivElement>(null);
  const review = useReview(box, runs, onOpen);
  // While something is picked they stay, also for the last one.
  const keys = (work.needs.length > 1 || !!review.at) && <ReviewKeys review={review} />;
  return (
    <PickedOne value={review.at}>
    <div ref={box}>
      {setup && (
        <div className="notice">
          <Tile icon={KeyRound} tone="blue" />
          <div>
            <strong>{claude ? 'Choose what does the work' : pi.outdated ? 'Update pi, the coding agent Tota runs' : pi.binaryPath ? 'Connect a model provider' : 'Install pi, the coding agent Tota runs'}</strong>
            <div>{claude ? 'Claude Code is on this computer and signed in.' : pi.binaryPath && !pi.outdated ? 'With an API key, or a plan you already have.' : 'Settings has the command.'}</div>
          </div>
          <button className={`btn ${claude ? '' : 'primary'}`} onClick={onSettings}>
            {claude ? 'Other options' : 'Open settings'}
          </button>
          {claude && (
            <button className="btn primary" onClick={() => void tota.updateConfig({ agent: CLAUDE_CODE })}>
              Use Claude Code
            </button>
          )}
        </div>
      )}

      {!project && !setup && !tota.config!.desk.on && !later && ws && (
        <AutomationCard
          tota={tota}
          onLater={() => {
            localStorage.setItem(LATER, 'yes');
            setLater(true);
            tota.say('You can turn this on in Settings, Automation');
          }}
        />
      )}

      {project && ws?.isGit && ws.hasCommits && !setup && !tota.howto[project] && !runs.some((r) => r.setsUp && isActive(r.status)) && !(tota.config!.setUpProjects && tota.config!.workspaces[project]?.setUpDue) && (
        <div className="notice">
          <Tile icon={FolderCog} tone="blue" />
          <div>
            <strong>{ws.name} isn’t set up yet</strong>
            <div>Let Tota find out how to install, check and run it.</div>
          </div>
          <button className="btn primary" onClick={() => void tota.attempt(() => api.setUpProject(project), `Setting up ${ws.name}`)}>
            {runs.some((r) => r.setsUp) ? 'Try again' : 'Set up'}
          </button>
        </div>
      )}

      <SharedNotice tota={tota} paths={project ? [project] : tota.config!.recentWorkspaces} onLook={onShared} />

      {!project && <Brief tota={tota} onOpen={onOpen} onPr={onPr} />}
      {!project && <DayPlan tota={tota} onOpen={onOpen} onPr={onPr} onAgain keys={keys} reviewing={!!review.at} />}

      {needs.length > 0 && (
        <div className="group">
          <div className="group-head">
            <Head icon={Bell} tone="amber" count={needs.length}>Needs you</Head>
            {(project || !desk?.plan) && keys}
          </div>
          {needs.map((r, n) => (
            <NeedRow key={r.id} run={r} first={n === 0} tota={tota} onOpen={onOpen} showRepo={many} />
          ))}
        </div>
      )}

      {working.length > 0 && (
        <div className="group">
          <Head icon={Rocket} tone="blue" count={working.length}>In progress</Head>
          {nested(working).map(({ run: r, depth }) => (
            <RunRow key={r.id} run={r} depth={depth} tota={tota} onOpen={onOpen} showRepo={many} />
          ))}
        </div>
      )}

      <Queue tota={tota} runs={work.queue} onOpen={onOpen} showRepo={many} />

      {desk && <DeskList onPr={onPr} tota={tota} desk={desk} planned={planned} onOpen={onOpen} />}

      {done.length > 0 && (
        <div className="group">
          <div className="group-head">
            {project ? <Head icon={History} tone="violet">Recent tasks</Head> : <Head icon={CheckCheck} tone="sage" count={done.length}>Finished today</Head>}
            {(!project || work.rest.length > done.length) && (
              <button className="link-btn" onClick={onAll}>
                <ListTree size={13} />
                All tasks
              </button>
            )}
          </div>
          {nested(done).map(({ run: r, depth }) => (
            <RunRow key={r.id} run={r} depth={depth} tota={tota} onOpen={onOpen} showRepo={many} />
          ))}
        </div>
      )}

      {project && ws && ws.changedFiles > 0 && (
        <div className="group">
          <Head icon={FilePen} tone="violet">Your own changes</Head>
          <div className="line">
            <Bits>
              <Bit icon={FileDiff} tone="amber" name="Uncommitted files">{plural(ws.changedFiles, 'file')}</Bit>
              <Bit icon={GitBranch} name="Branch">{ws.branch}</Bit>
            </Bits>
            <button
              className="btn"
              onClick={() =>
                void start(
                  'Review my uncommitted changes for bugs, edge cases and missing tests. Untracked files are listed by git status; read those too.',
                  `Review uncommitted changes on ${ws.branch}`,
                  'review',
                )
              }
            >
              <SearchCheck size={14} className="ink-sage" />
              Review
            </button>
          </div>
        </div>
      )}

      {runs.length === 0 && ws && todoCount(desk) === 0 && (
        <Empty icon={<Sparkles size={20} className="nav-today" />} title={project ? `Hand off the first task in ${ws.name}` : 'Hand off your first task'}>
          <p>
            Describe a change below. Tota works in a separate copy and shows you the result.
          </p>
          <button
            className="btn"
            onClick={() =>
              void start(
                'Give me a tour of this repository: what it does, how it is structured, how to run and test it, and anything that looks fragile.',
                `Tour of ${ws.name}`,
                'ask',
              )
            }
          >
            <Compass size={14} className="ink-violet" />
            Take a tour of {ws.name}
          </button>
        </Empty>
      )}
    </div>
    </PickedOne>
  );
}

/** Something that waits for the user, with everything needed to deal with it folded in. The first is open. */
function NeedRow({ run: r, first, tota, onOpen, showRepo }: { run: Run; first: boolean; tota: Tota; onOpen: (id: string) => void; showRepo: boolean }) {
  const [chosen, setChosen] = useState<boolean | null>(null);
  const folds = hasMore(r);
  const picked = usePicked(r.id);
  const open = folds && (picked || (chosen ?? first));
  return (
    <div className={`need ${open ? 'open' : ''} ${picked ? 'picked' : ''}`} data-need={r.id} aria-current={picked || undefined}>
      <RunRow run={r} tota={tota} onOpen={onOpen} onFold={folds ? () => setChosen(!open) : undefined} showRepo={showRepo} open={open} />
      {r.status === 'error' && !r.seen && <SeenHere id={r.id} />}
      <Reveal open={open}>
        <NeedBody run={r} tota={tota} onOpen={onOpen} />
      </Reveal>
    </div>
  );
}

/** Clears a failure's badge once its row has actually been on screen. */
function SeenHere({ id }: { id: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  const [shown, setShown] = useState(false);
  useEffect(() => {
    const watch = new IntersectionObserver(([e]) => e.isIntersecting && setShown(true));
    watch.observe(ref.current!);
    return () => watch.disconnect();
  }, []);
  useSeen(shown ? [id] : []);
  return <span ref={ref} className="seen-mark" />;
}
