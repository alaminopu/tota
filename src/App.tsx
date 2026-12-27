import React, { useEffect, useRef, useState } from 'react';
import { Activity, ChevronsUpDown, FolderOpen, GitBranch, Inbox, Pause, Play, Plus, Repeat, Settings, Sun } from 'lucide-react';
import { api } from './lib/api';
import { baseName, isActive, money, needsYou } from './lib/format';
import { useTota } from './lib/useTota';
import ActivityView from './components/ActivityView';
import Composer from './components/Composer';
import InboxView from './components/InboxView';
import RoutinesView from './components/RoutinesView';
import RunView from './components/RunView';
import SettingsView, { type SettingsTab } from './components/SettingsView';
import Today from './components/Today';

type View = 'today' | 'inbox' | 'routines' | 'activity' | 'settings';

export default function App() {
  const tota = useTota();
  const [view, setView] = useState<View>('today');
  const [runId, setRunId] = useState<string | null>(null);
  const [settingsTab, setSettingsTab] = useState<SettingsTab>('agent');
  const input = useRef<HTMLTextAreaElement>(null);
  const scroll = useRef<HTMLDivElement>(null);
  const { config, workspace: ws, runs, paused } = tota;

  const go = (v: View) => {
    setView(v);
    setRunId(null);
  };
  const settings = (tab: SettingsTab) => {
    setSettingsTab(tab);
    go('settings');
  };
  const newTask = () => {
    setRunId(null);
    setView((v) => (v === 'settings' || v === 'routines' ? 'today' : v));
    // After the reply box, if any, has turned back into the new-task box.
    window.setTimeout(() => input.current?.focus(), 0);
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.metaKey || e.ctrlKey)) return;
      const k = e.key.toLowerCase();
      if (k === 'k' || k === 'n') newTask();
      else if (k === ',') go('settings');
      else if (k === '1') go('today');
      else if (k === '2') go('inbox');
      else if (k === '3') go('routines');
      else if (k === '4') go('activity');
      else return;
      e.preventDefault();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);
  useEffect(() => {
    if (!runId) scroll.current?.scrollTo(0, 0);
  }, [view, runId]);

  if (tota.fatal) return <div className="splash">Tota could not start: {tota.fatal}</div>;
  if (!config) return <div className="splash" data-tauri-drag-region />;

  const pick = () =>
    void tota.attempt(async () => {
      const path = await api.pickFolder();
      if (path) await tota.openWorkspace(path);
    });

  const run = runs.find((r) => r.id === runId) ?? null;
  const needs = runs.filter(needsYou).length;
  const active = runs.filter((r) => isActive(r.status));
  const recent = config.recentWorkspaces.filter((p) => p !== ws?.path);

  const nav = (id: View, name: string, icon: React.ReactNode, count?: number) => (
    <button className="nav" aria-current={view === id && !run ? 'page' : undefined} onClick={() => go(id)}>
      {icon}
      {name}
      {!!count && <span className="nav-count">{count}</span>}
    </button>
  );

  return (
    <div className="shell">
      <aside className="sidebar">
        <div className="drag" data-tauri-drag-region />
        <div className="ws">
          <div className="ws-text">
            <div className="ws-name">{ws?.exists ? ws.name : 'No project open'}</div>
            {ws?.exists && (
              <div className="ws-branch">
                {ws.isGit && <GitBranch size={11} />}
                {ws.isGit ? ws.branch : 'Not a git repository'}
              </div>
            )}
          </div>
          <ChevronsUpDown size={14} />
          <select
            aria-label="Switch project"
            value=""
            onChange={(e) => {
              if (e.target.value === '+') pick();
              else if (e.target.value) void tota.attempt(() => tota.openWorkspace(e.target.value));
              setRunId(null);
            }}
          >
            <option value="" disabled>
              Switch project
            </option>
            {recent.map((p) => (
              <option key={p} value={p}>
                {baseName(p)}
              </option>
            ))}
            <option value="+">Open folder…</option>
          </select>
        </div>
        <button className="new-task" onClick={newTask}>
          <Plus size={16} />
          New task
          <kbd>{tota.boot?.platform === 'macos' ? '⌘K' : 'Ctrl K'}</kbd>
        </button>
        <nav>
          {nav('today', 'Today', <Sun size={16} />, needs)}
          {nav('inbox', 'Inbox', <Inbox size={16} />)}
          {nav('routines', 'Routines', <Repeat size={16} />)}
          {nav('activity', 'Activity', <Activity size={16} />)}
        </nav>
        {active.length > 0 && (
          <div className="side-runs">
            <div className="side-label">In progress</div>
            {active.slice(0, 6).map((r) => (
              <button key={r.id} className="side-run" aria-current={runId === r.id ? 'page' : undefined} onClick={() => setRunId(r.id)}>
                {r.status === 'waiting' ? <span className="dot amber" /> : <span className="spinner" />}
                <span>{r.title}</span>
              </button>
            ))}
          </div>
        )}
        <div className="side-foot">
          {nav('settings', 'Settings', <Settings size={16} />)}
          <div className="spend">
            <span>{money(tota.spentToday)} today</span>
            <button className="btn small" onClick={() => void tota.setPaused(!paused)} title={paused ? undefined : 'Stop all tasks and routines'}>
              {paused ? <Play size={11} /> : <Pause size={11} />}
              {paused ? 'Resume' : 'Pause all'}
            </button>
          </div>
        </div>
      </aside>

      <main className="canvas">
        <div className="drag" data-tauri-drag-region />
        {paused && (
          <div className="ribbon">
            Everything is paused. Running tasks were stopped and routines won’t start.
            <button className="btn small" onClick={() => void tota.setPaused(false)}>
              Resume
            </button>
          </div>
        )}
        <div className="scroll" ref={scroll}>
          {!ws?.exists && !run && (view === 'inbox' || (view === 'today' && runs.length === 0)) ? (
            <div className="welcome">
              <h1>Welcome to Tota</h1>
              <p>Hand coding tasks to an agent that works in its own copy of your project, then review what it did.</p>
              <button className="btn primary" onClick={pick}>
                <FolderOpen size={15} />
                Open a project
              </button>
              {ws && ws.path && <p className="dim">The last project, {ws.path}, was not found.</p>}
            </div>
          ) : run ? (
            <RunView key={run.id} run={run} tota={tota} onBack={() => setRunId(null)} onStarted={setRunId} onSettings={() => settings('agent')} />
          ) : view === 'today' ? (
            <Today tota={tota} onOpen={setRunId} onStarted={setRunId} onSettings={() => settings('agent')} />
          ) : view === 'inbox' ? (
            <InboxView tota={tota} onStarted={setRunId} onSettings={settings} />
          ) : view === 'routines' ? (
            <RoutinesView tota={tota} onShowToday={() => go('today')} />
          ) : view === 'activity' ? (
            <ActivityView tota={tota} onOpen={setRunId} />
          ) : (
            <SettingsView tota={tota} tab={settingsTab} onTab={setSettingsTab} />
          )}
        </div>
        {ws?.exists && (run || view === 'today' || view === 'inbox') && (
          <Composer tota={tota} run={run} onStarted={setRunId} inputRef={input} />
        )}
      </main>

      <div className={`toast ${tota.toast ? 'show' : ''} ${tota.toast?.bad ? 'bad' : ''}`} role="status">
        {tota.toast?.text}
      </div>
    </div>
  );
}
