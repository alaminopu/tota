import React, { useEffect, useRef, useState } from 'react';
import { Archive, ArchiveRestore, ChevronRight, Sparkles, Trash2 } from 'lucide-react';
import type { Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { baseName, isActive, modeName, money, plural, timeAgo } from '../lib/format';
import { brief, dayKey, fromKey, greeting, readyProposals, todoCount } from '../lib/desk';
import { settled } from '../lib/tasks';
import { useWork, type Work } from '../lib/work';
import { useDay, useSeen } from '../lib/useTota';
import { AutomationCard } from './Automation';
import DayStrip from './DayStrip';
import DeskList from './DeskList';
import GateCard from './GateCard';
import PastDay, { pastBrief } from './PastDay';
import type { PrPageOf } from './PullRequest';
import ProposalCard from './ProposalCard';
import { ReportSummary } from './Report';
import Schedule, { useNow } from './Schedule';
import { Empty, Menu, ModeIcon, Reveal, StatusTag, type MenuItem } from './ui';

const LATER = 'tota-automation-later';

export function RunRow({ run, tota, onOpen, showRepo, open }: { run: Run; tota: Tota; onOpen: (id: string) => void; showRepo?: boolean; open?: boolean }) {
  const last = [
    modeName[run.mode],
    showRepo && baseName(run.workspace),
    run.source?.label,
    run.filesChanged > 0 && `${plural(run.filesChanged, 'file')} +${run.additions} −${run.deletions}`,
    run.costUsd > 0 && money(run.costUsd),
  ].filter(Boolean);
  return (
    <div className="run-line">
      <button className="run-row" aria-expanded={open} onClick={() => onOpen(run.id)}>
        <ModeIcon mode={run.mode} />
        <span className="run-main">
          <span className="run-title">{run.title}</span>
          <span className="run-meta">{last.join(' · ')}</span>
        </span>
        <StatusTag run={run} />
        <span className="run-time">{timeAgo(run.updatedAt)}</span>
        <ChevronRight size={15} className={`run-chev ${open === undefined ? '' : open ? 'fold open' : 'fold'}`} />
      </button>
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
}: {
  tota: Tota;
  onOpen: (id: string) => void;
  onSettings: () => void;
  onCalendar: () => void;
  onPr: (pr: PrPageOf) => void;
}) {
  const now = useNow();
  const today = dayKey(now);
  const [picked, setPicked] = useState<string | null>(null);
  const day = picked ?? today;
  const onDay = (key: string) => setPicked(key === dayKey(Date.now()) ? null : key);
  const data = useDay(day, tota.secrets.calendar);
  const work = useWork(tota);
  const meetings = (data.day?.events ?? []).filter((e) => !e.allDay && e.start > now).length;

  return (
    <section>
      <header className="page-head day-head">
        <div>
          <h1>{day === today ? greeting(new Date(now).getHours()) : fromKey(day).toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'long' })}</h1>
          <p>
            {day === today
              ? brief(work.needs, work.working.length, todoCount(work.desk), meetings)
              : day < today ? pastBrief(data.day, tota.runs) : 'Not here yet.'}
          </p>
        </div>
        <DayStrip day={day} today={today} runs={tota.runs} onDay={onDay} />
      </header>
      <div className="day-grid" key={day}>
        <Schedule events={data.day?.events ?? null} error={data.day?.calendarError} live={day === today} connected={tota.secrets.calendar} onConnect={onCalendar} />
        <div className="day-main">
          {day === today ? <Board tota={tota} work={work} onOpen={onOpen} onSettings={onSettings} onPr={onPr} /> : <PastDay tota={tota} day={data.day} past={day < today} onOpen={onOpen} />}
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
}: {
  tota: Tota;
  work: Work;
  project?: string;
  onOpen: (id: string) => void;
  onSettings: () => void;
  onPr: (pr: PrPageOf) => void;
  /** Opens the list of every task. */
  onAll?: () => void;
}) {
  const { pi } = tota;
  const { desk, needs, working, runs } = work;
  const [later, setLater] = useState(() => localStorage.getItem(LATER) === 'yes');
  const ws = tota.workspace?.exists && (!project || tota.workspace.path === project) ? tota.workspace : null;
  const many = !project && new Set(runs.map((r) => r.workspace)).size > 1;
  const setup = pi && (!pi.binaryPath || pi.configuredProviders.length === 0);
  const done = project ? work.rest.slice(0, 5) : work.finished;
  const start = (prompt: string, title: string, mode: 'review' | 'ask') =>
    tota.attempt(async () => onOpen((await api.start({ prompt, title, mode, workspace: ws!.path })).id));
  return (
    <>
      {setup && (
        <div className="notice">
          <div>
            <strong>{pi.binaryPath ? 'Connect a model provider' : 'Install pi, the coding agent Tota runs'}</strong>
            <div>{pi.binaryPath ? 'Use Claude or another model with an API key, or sign in with your ChatGPT or Copilot plan.' : 'Settings has the install command.'}</div>
          </div>
          <button className="btn primary" onClick={onSettings}>
            Open settings
          </button>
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
          <div>
            <strong>{ws.name} isn’t set up yet</strong>
            <div>Tota can install, check and start it in a separate copy, and remember how. Tasks then start right away.</div>
          </div>
          <button className="btn primary" onClick={() => void tota.attempt(() => api.setUpProject(project), `Setting up ${ws.name}`)}>
            {runs.some((r) => r.setsUp) ? 'Try again' : 'Set up'}
          </button>
        </div>
      )}

      {needs.length > 0 && (
        <div className="group">
          <h2>Needs you</h2>
          {needs.map((r, n) => (
            <NeedRow key={r.id} run={r} first={n === 0} tota={tota} onOpen={onOpen} showRepo={many} />
          ))}
        </div>
      )}

      {working.length > 0 && (
        <div className="group">
          <h2>In progress</h2>
          {working.map((r) => (
            <RunRow key={r.id} run={r} tota={tota} onOpen={onOpen} showRepo={many} />
          ))}
        </div>
      )}

      {desk && <DeskList onPr={onPr} tota={tota} desk={desk} onOpen={onOpen} />}

      {done.length > 0 && (
        <div className="group">
          <div className="group-head">
            <h2>{project ? 'Recent tasks' : 'Finished today'}</h2>
            {project && work.rest.length > done.length && (
              <button className="link-btn" onClick={onAll}>
                All tasks
              </button>
            )}
          </div>
          {done.map((r) => (
            <RunRow key={r.id} run={r} tota={tota} onOpen={onOpen} showRepo={many} />
          ))}
        </div>
      )}

      {project && ws && ws.changedFiles > 0 && (
        <div className="group">
          <h2>Your own changes</h2>
          <div className="line">
            <span>
              {plural(ws.changedFiles, 'uncommitted file')} on <span className="mono">{ws.branch}</span>
            </span>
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
              Review
            </button>
          </div>
        </div>
      )}

      {runs.length === 0 && ws && todoCount(desk) === 0 && (
        <Empty icon={<Sparkles size={20} className="nav-today" />} title={project ? `Hand off the first task in ${ws.name}` : 'Hand off your first task'}>
          <p>
            Describe a change below. Tota works on its own branch in a separate copy of the project, then shows you the
            diff. Your files stay as they are until you apply it.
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
            Or start with a tour of {ws.name}
          </button>
        </Empty>
      )}
    </>
  );
}

/** Something that waits for the user, with everything needed to deal with it folded in. The first is open. */
function NeedRow({ run: r, first, tota, onOpen, showRepo }: { run: Run; first: boolean; tota: Tota; onOpen: (id: string) => void; showRepo: boolean }) {
  const [chosen, setChosen] = useState<boolean | null>(null);
  const proposals = readyProposals(r);
  const folds = r.gates.length > 0 || proposals.length > 0 || r.status === 'review';
  const open = folds && (chosen ?? first);
  return (
    <div className={`need ${open ? 'open' : ''}`}>
      <RunRow run={r} tota={tota} onOpen={folds ? () => setChosen(!open) : onOpen} showRepo={showRepo} open={folds ? open : undefined} />
      {r.status === 'error' && !r.seen && <SeenHere id={r.id} />}
      <Reveal open={open}>
        <div className="need-body">
          {r.gates.map((g) => (
            <GateCard key={g.id} run={r} gate={g} tota={tota} />
          ))}
          {proposals.map((p) => (
            <ProposalCard key={`${p.id}:${p.body}`} run={r} proposal={p} tota={tota}>
              {p.kind === 'pr_review' && r.report && <ReportSummary report={r.report} />}
            </ProposalCard>
          ))}
          {r.status === 'review' && r.evidence?.summary && <p className="need-summary">{r.evidence.summary}</p>}
          <button className="btn small need-open" onClick={() => onOpen(r.id)}>
            {r.status === 'review' ? 'Review changes' : r.report ? 'Read the whole review' : 'Open task'}
            <ChevronRight size={12} />
          </button>
        </div>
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
