import React, { useEffect, useRef, useState } from 'react';
import { Activity, Folder, FolderOpen, FolderPlus, Inbox, Pause, Play, Plug, Plus, Repeat, Settings, Sun, X } from 'lucide-react';
import { api } from './lib/api';
import { baseName, isActive, money, needsYou } from './lib/format';
import { useTota } from './lib/useTota';
import ActivityView from './components/ActivityView';
import Composer, { useDrafts } from './components/Composer';
import InboxView from './components/InboxView';
import IntegrationsView, { type InboxSource } from './components/IntegrationsView';
import RoutinesView from './components/RoutinesView';
import RunView from './components/RunView';
import SettingsView, { type SettingsTab } from './components/SettingsView';
import Today from './components/Today';

type View = 'today' | 'inbox' | 'routines' | 'integrations' | 'activity' | 'settings';

export default function App() {
  const tota = useTota();
  const [view, setView] = useState<View>('today');
  const [runId, setRunId] = useState<string | null>(null);
  const [settingsTab, setSettingsTab] = useState<SettingsTab>('agent');
  const [source, setSource] = useState<InboxSource | null>(null);
  const [asking, setAsking] = useState(false);
  const drafts = useDrafts();
  const scroll = useRef<HTMLDivElement>(null);
  const { config, workspace: ws, runs, paused } = tota;

  const go = (v: View) => {
    setAsking(false);
    setView(v);
    setRunId(null);
  };
  const agentSettings = () => {
    setSettingsTab('agent');
    go('settings');
  };
  const hasProject = useRef(false);
  hasProject.current = !!ws?.exists;
  /** Asks for a folder and opens it. False when cancelled or it could not be opened. */
  const pick = async () => {
    let path: string | null = null;
    const ok = await tota.attempt(async () => {
      path = await api.pickFolder();
      if (path) await tota.openWorkspace(path);
    });
    return ok && !!path;
  };
  const newTask = () => {
    // A task needs a project, so without one this asks for the folder first.
    if (hasProject.current) setAsking(true);
    else void pick().then((opened) => opened && setAsking(true));
  };

  // The shortcut is set up once, and must not keep using the first render's version.
  const latestNewTask = useRef(newTask);
  latestNewTask.current = newTask;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.metaKey || e.ctrlKey)) return;
      const k = e.key.toLowerCase();
      if (k === 'k' || k === 'n') latestNewTask.current();
      else if (k === ',') go('settings');
      else if (k === '1') go('today');
      else if (k === '2') go('inbox');
      else if (k === '3') go('routines');
      else if (k === '4') go('integrations');
      else if (k === '5') go('activity');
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

  const run = runs.find((r) => r.id === runId) ?? null;
  const needs = runs.filter(needsYou).length;
  const active = runs.filter((r) => isActive(r.status));
  const projects = config.recentWorkspaces;
  const open = (path: string) => {
    setRunId(null);
    if (path !== ws?.path) void tota.attempt(() => tota.openWorkspace(path));
  };

  const nav = (id: View, name: string, icon: React.ReactNode, count?: number) => (
    <button className="nav" aria-current={view === id && !run ? 'page' : undefined} onClick={() => go(id)}>
      {icon}
      {name}
      {!!count && <span className="nav-count">{count}</span>}
    </button>
  );

  // A dialog covers and silences the rest of the page, so while one is open the message goes inside it.
  const toast = (
    <div className={`toast ${tota.toast ? 'show' : ''} ${tota.toast?.bad ? 'bad' : ''}`} role="status">
      {tota.toast?.text}
    </div>
  );

  return (
    <div className="shell">
      <aside className="sidebar">
        <div className="drag" data-tauri-drag-region />
        <button className="new-task" onClick={newTask}>
          <Plus size={16} />
          New task
          <kbd>{tota.boot?.platform === 'macos' ? '⌘K' : 'Ctrl K'}</kbd>
        </button>
        <nav>
          {nav('today', 'Today', <Sun size={16} className="nav-today" />, needs)}
          {nav('inbox', 'Inbox', <Inbox size={16} className="nav-inbox" />)}
          {nav('routines', 'Routines', <Repeat size={16} className="nav-routines" />)}
          {nav('integrations', 'Integrations', <Plug size={16} className="nav-integrations" />, tota.integrations.filter((s) => s.enabled && s.status === 'signin').length)}
          {nav('activity', 'Activity', <Activity size={16} className="nav-activity" />)}
        </nav>
        <div className="side-projects">
          <div className="side-label">
            Projects
            <button aria-label="Open a folder" title="Open a folder" onClick={() => void pick()}>
              <FolderPlus size={14} />
            </button>
          </div>
          {projects.map((p) => {
            const here = active.filter((r) => r.workspace === p);
            const waiting = runs.filter((r) => r.workspace === p && needsYou(r)).length;
            return (
              <div key={p} className="project">
                <button className="side-run" aria-current={ws?.path === p ? 'true' : undefined} title={p} onClick={() => open(p)}>
                  <Folder size={14} />
                  <span>{baseName(p)}</span>
                  {waiting > 0 ? <span className="nav-count">{waiting}</span> : here.length > 0 && <span className="spinner" title={`${here.length} in progress`} />}
                </button>
                {ws?.path !== p && here.length === 0 && (
                  <button
                    className="project-hide"
                    aria-label={`Hide ${baseName(p)}`}
                    title="Hide from this list. Nothing is deleted"
                    onClick={() => void tota.updateConfig({ recentWorkspaces: projects.filter((x) => x !== p) })}
                  >
                    <X size={12} />
                  </button>
                )}
              </div>
            );
          })}
          {projects.length === 0 && (
            <button className="side-run" onClick={() => void pick()}>
              <FolderPlus size={14} />
              <span>Open a folder…</span>
            </button>
          )}
        </div>
        {active.length > 0 && (
          <div className="side-runs">
            <div className="side-label">In progress</div>
            {active.slice(0, 6).map((r) => (
              <button key={r.id} className="side-run" aria-current={runId === r.id ? 'page' : undefined} onClick={() => setRunId(r.id)}>
                {r.status === 'waiting' ? <span className="dot amber" /> : <span className="spinner" />}
                <span title={`${r.title} (${baseName(r.workspace)})`}>{r.title}</span>
              </button>
            ))}
          </div>
        )}
        <div className="side-foot">
          {nav('settings', 'Settings', <Settings size={16} className="nav-settings" />)}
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
              <button className="btn primary" onClick={() => void pick()}>
                <FolderOpen size={15} />
                Open a project
              </button>
              {ws && ws.path && <p className="dim">The last project, {ws.path}, was not found.</p>}
            </div>
          ) : run ? (
            <RunView key={run.id} run={run} tota={tota} onBack={() => setRunId(null)} onStarted={setRunId} onSettings={agentSettings} />
          ) : view === 'today' ? (
            <Today tota={tota} onOpen={setRunId} onStarted={setRunId} onSettings={agentSettings} />
          ) : view === 'inbox' ? (
            <InboxView
              tota={tota}
              onStarted={setRunId}
              onSettings={(id) => {
                setSource(id);
                go('integrations');
              }}
            />
          ) : view === 'routines' ? (
            <RoutinesView tota={tota} onShowToday={() => go('today')} />
          ) : view === 'integrations' ? (
            <IntegrationsView tota={tota} source={source} onSource={setSource} />
          ) : view === 'activity' ? (
            <ActivityView tota={tota} onOpen={setRunId} />
          ) : (
            <SettingsView tota={tota} tab={settingsTab} onTab={setSettingsTab} />
          )}
        </div>
        {ws?.exists && (run || view === 'today' || view === 'inbox') && (
          <Composer tota={tota} run={run} onStarted={setRunId} drafts={drafts} />
        )}
      </main>

      {asking && (
        <NewTask onClose={() => setAsking(false)}>
          <Composer
            tota={tota}
            run={null}
            drafts={drafts}
            onStarted={(id) => {
              setAsking(false);
              setRunId(id);
            }}
          />
          {toast}
        </NewTask>
      )}
      {!asking && toast}
    </div>
  );
}

/** The new-task box over whatever page is open. Escape or a click outside closes it, and the text is kept. */
function NewTask({ onClose, children }: { onClose: () => void; children: React.ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    ref.current?.showModal();
    ref.current?.querySelector('textarea')?.focus();
  }, []);
  return (
    <dialog ref={ref} className="new-task-box" aria-labelledby="new-task-title" onClose={onClose} onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="new-task-head">
        <h2 id="new-task-title">New task</h2>
        <button className="btn icon" aria-label="Close" onClick={onClose}>
          <X size={15} />
        </button>
      </div>
      {children}
    </dialog>
  );
}
