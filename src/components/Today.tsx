import React, { useEffect, useRef, useState } from 'react';
import { ChevronRight, Sparkles } from 'lucide-react';
import type { Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { baseName, isActive, modeName, money, needsYou, plural, timeAgo } from '../lib/format';
import { brief, dayKey, deskGroups, fromKey, greeting, readyProposals, sortNeeds, taskOf } from '../lib/desk';
import { useDay, useSeen } from '../lib/useTota';
import { AutomationCard } from './Automation';
import DayStrip from './DayStrip';
import DeskList, { todoCount } from './DeskList';
import GateCard from './GateCard';
import PastDay, { pastBrief } from './PastDay';
import type { PrPageOf } from './PullRequest';
import ProposalCard from './ProposalCard';
import { ReportSummary } from './Report';
import Schedule, { useNow } from './Schedule';
import { Empty, ModeIcon, Reveal, StatusTag } from './ui';

const LATER = 'tota-automation-later';

export function RunRow({ run, onOpen, showRepo, open }: { run: Run; onOpen: (id: string) => void; showRepo?: boolean; open?: boolean }) {
  const last = [
    modeName[run.mode],
    showRepo && baseName(run.workspace),
    run.source?.label,
    run.filesChanged > 0 && `${plural(run.filesChanged, 'file')} +${run.additions} −${run.deletions}`,
    run.costUsd > 0 && money(run.costUsd),
  ].filter(Boolean);
  return (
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
  );
}

export default function Today({
  tota,
  onOpen,
  onStarted,
  onSettings,
  onCalendar,
  onPr,
}: {
  tota: Tota;
  onOpen: (id: string) => void;
  onStarted: (id: string) => void;
  onSettings: () => void;
  onCalendar: () => void;
  onPr: (pr: PrPageOf) => void;
}) {
  const { runs, workspace: ws, pi, desk } = tota;
  const now = useNow();
  const today = dayKey(now);
  const [picked, setPicked] = useState<string | null>(null);
  const day = picked ?? today;
  const onDay = (key: string) => setPicked(key === dayKey(Date.now()) ? null : key);
  const data = useDay(day, tota.secrets.calendar);
  const [later, setLater] = useState(() => localStorage.getItem(LATER) === 'yes');
  // A failure keeps its place here until you leave, so nothing jumps once you have seen it.
  const failed = runs.filter((r) => r.status === 'error' && !r.seen).map((r) => r.id);
  const kept = useRef(new Set<string>()).current;
  failed.forEach((id) => kept.add(id));
  const needs = sortNeeds(runs.filter((r) => needsYou(r) || (r.status === 'error' && kept.has(r.id))));
  const working = runs.filter((r) => isActive(r.status) && r.status !== 'waiting');
  const onDesk = new Set(desk ? deskGroups(desk.items, runs).flatMap((g) => g.items.map((i) => taskOf(i, runs)?.id)) : []);
  const finished = runs.filter((r) => !needs.includes(r) && !onDesk.has(r.id) && !isActive(r.status) && dayKey(r.updatedAt) === today);
  const multi = new Set(runs.map((r) => r.workspace)).size > 1;
  const meetings = (data.day?.events ?? []).filter((e) => !e.allDay && e.start > now).length;

  const start = (prompt: string, title: string, mode: 'review' | 'ask') =>
    tota.attempt(async () => onStarted((await api.start({ prompt, title, mode, workspace: ws!.path })).id));

  const setup = pi && (!pi.binaryPath || pi.configuredProviders.length === 0);

  const board = () => (
    <>
      {setup && (
        <div className="notice">
          <div>
            <strong>{pi.binaryPath ? 'Connect a model provider' : 'Install pi, the coding agent Tota runs'}</strong>
            <div>{pi.binaryPath ? 'Sign in with ChatGPT or Copilot, or add an API key, to run your first task.' : 'Settings has the install command.'}</div>
          </div>
          <button className="btn primary" onClick={onSettings}>
            Open settings
          </button>
        </div>
      )}

      {!setup && !tota.config!.desk.on && !later && ws?.exists && (
        <AutomationCard
          tota={tota}
          onLater={() => {
            localStorage.setItem(LATER, 'yes');
            setLater(true);
            tota.say('You can turn this on in Settings, Automation');
          }}
        />
      )}

      {needs.length > 0 && (
        <div className="group">
          <h2>Needs you</h2>
          {needs.map((r, n) => (
            <NeedRow key={r.id} run={r} first={n === 0} tota={tota} onOpen={onOpen} showRepo={multi} />
          ))}
        </div>
      )}

      {working.length > 0 && (
        <div className="group">
          <h2>In progress</h2>
          {working.map((r) => (
            <RunRow key={r.id} run={r} onOpen={onOpen} showRepo={multi} />
          ))}
        </div>
      )}

      {desk && <DeskList onPr={onPr} tota={tota} desk={desk} onOpen={onOpen} />}

      {finished.length > 0 && (
        <div className="group">
          <h2>Finished today</h2>
          {finished.map((r) => (
            <RunRow key={r.id} run={r} onOpen={onOpen} showRepo={multi} />
          ))}
        </div>
      )}

      {ws?.exists && ws.changedFiles > 0 && (
        <div className="group">
          <h2>Your working tree in {ws.name}</h2>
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

      {runs.length === 0 && ws?.exists && todoCount(desk) === 0 && (
        <Empty icon={<Sparkles size={20} className="nav-today" />} title="Hand off your first task">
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

  return (
    <section>
      <header className="page-head day-head">
        <div>
          <h1>{day === today ? greeting(new Date(now).getHours()) : fromKey(day).toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'long' })}</h1>
          <p>
            {day === today
              ? brief(needs, working.length, todoCount(desk), meetings)
              : day < today ? pastBrief(data.day) : 'Not here yet.'}
          </p>
        </div>
        <DayStrip day={day} today={today} runs={runs} onDay={onDay} />
      </header>
      <div className="day-grid" key={day}>
        <Schedule events={data.day?.events ?? null} error={data.day?.calendarError} live={day === today} connected={tota.secrets.calendar} onConnect={onCalendar} />
        <div className="day-main">
          {day === today ? board() : <PastDay day={data.day} past={day < today} onOpen={onOpen} />}
        </div>
      </div>
    </section>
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
      <RunRow run={r} onOpen={folds ? () => setChosen(!open) : onOpen} showRepo={showRepo} open={folds ? open : undefined} />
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
