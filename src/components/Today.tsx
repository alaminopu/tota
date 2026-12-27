import React, { useEffect, useRef, useState } from 'react';
import { ChevronRight, Sparkles } from 'lucide-react';
import type { Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { baseName, isActive, modeName, money, needsYou, plural, timeAgo } from '../lib/format';
import GateCard from './GateCard';
import { useSeen } from '../lib/useTota';
import { Empty, ModeIcon, StatusTag } from './ui';

export function RunRow({ run, onOpen, showRepo }: { run: Run; onOpen: (id: string) => void; showRepo?: boolean }) {
  const last = [
    modeName[run.mode],
    showRepo && baseName(run.workspace),
    run.source?.label,
    run.filesChanged > 0 && `${plural(run.filesChanged, 'file')} +${run.additions} −${run.deletions}`,
    run.costUsd > 0 && money(run.costUsd),
  ].filter(Boolean);
  return (
    <button className="run-row" onClick={() => onOpen(run.id)}>
      <ModeIcon mode={run.mode} />
      <span className="run-main">
        <span className="run-title">{run.title}</span>
        <span className="run-meta">{last.join(' · ')}</span>
      </span>
      <StatusTag run={run} />
      <span className="run-time">{timeAgo(run.updatedAt)}</span>
      <ChevronRight size={15} className="run-chev" />
    </button>
  );
}

export default function Today({
  tota,
  onOpen,
  onStarted,
  onSettings,
}: {
  tota: Tota;
  onOpen: (id: string) => void;
  onStarted: (id: string) => void;
  onSettings: () => void;
}) {
  const { runs, workspace: ws, pi } = tota;
  const midnight = new Date().setHours(0, 0, 0, 0);
  // A failure keeps its place here until you leave, so nothing jumps once you have seen it.
  const failed = runs.filter((r) => r.status === 'error' && !r.seen).map((r) => r.id);
  const kept = useRef(new Set<string>()).current;
  failed.forEach((id) => kept.add(id));
  const needs = runs.filter((r) => needsYou(r) || (r.status === 'error' && kept.has(r.id)));
  const working = runs.filter((r) => isActive(r.status) && r.status !== 'waiting');
  const finished = runs.filter((r) => !needs.includes(r) && !isActive(r.status) && r.updatedAt >= midnight);
  const multi = new Set(runs.map((r) => r.workspace)).size > 1;

  const start = (prompt: string, title: string, mode: 'review' | 'ask') =>
    tota.attempt(async () => onStarted((await api.start({ prompt, title, mode, workspace: ws!.path })).id));

  const setup = pi && (!pi.binaryPath || pi.configuredProviders.length === 0);

  return (
    <section>
      <header className="page-head">
        <div>
          <h1>Today</h1>
          <p>
            {needs.length === 0 && working.length === 0
              ? 'Nothing is waiting on you.'
              : [needs.length > 0 && `${needs.length} waiting on you`, working.length > 0 && `${working.length} in progress`]
                  .filter(Boolean)
                  .join(', ')}
          </p>
        </div>
      </header>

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

      {needs.length > 0 && (
        <div className="group">
          <h2>Needs you</h2>
          {needs.map((r) => (
            <div key={r.id} className={r.gates.length ? 'run-with-gate' : ''}>
              <RunRow run={r} onOpen={onOpen} showRepo={multi} />
              {r.status === 'error' && !r.seen && <SeenHere id={r.id} />}
              {r.gates.map((g) => (
                <GateCard key={g.id} run={r} gate={g} tota={tota} />
              ))}
            </div>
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

      {runs.length === 0 && ws?.exists && (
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
    </section>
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
