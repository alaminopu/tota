import React, { useEffect, useRef, useState } from 'react';
import { AlertTriangle, Check, CircleStop, Folder, FolderOpen, FolderPlus, Plus, Repeat, Search as Glass, Settings, Sun, X } from 'lucide-react';
import { listen } from '@tauri-apps/api/event';
import { api } from './lib/api';
import { baseName, isActive, needsYou, statusText } from './lib/format';
import { sortNeeds } from './lib/desk';
import { nested } from './lib/tasks';
import { inLine, queueOf } from './lib/queue';
import type { Run } from './lib/types';
import { useTota } from './lib/useTota';
import Composer, { useDrafts } from './components/Composer';
import { hueOf, markOf } from './components/marks';
import type { InboxSource } from './components/IntegrationsView';
import ProjectView, { type ProjectTab } from './components/ProjectView';
import PullRequest, { type PrPageOf } from './components/PullRequest';
import RoutinesView from './components/RoutinesView';
import Search from './components/Search';
import RunView from './components/RunView';
import SettingsView, { signIns, type SettingsTab } from './components/SettingsView';
import { SHARED_ROW } from './components/Shared';
import Today from './components/Today';
import { still, useMarker } from './components/ui';

type View = 'today' | 'project' | 'routines' | 'settings';

export default function App() {
  const tota = useTota();
  const [view, setView] = useState<View>('today');
  const [runId, setRunId] = useState<string | null>(null);
  const [pr, setPr] = useState<PrPageOf | null>(null);
  const [settingsTab, setSettingsTab] = useState<SettingsTab>('agent');
  const [project, setProject] = useState<{ path: string; tab: ProjectTab; missing?: boolean } | null>(null);
  const [source, setSource] = useState<InboxSource | null>(null);
  const [asking, setAsking] = useState(false);
  const [finding, setFinding] = useState(false);
  /** The task a new one is started from. */
  const [under, setUnder] = useState<string | null>(null);
  const drafts = useDrafts();
  const pages = useMarker<HTMLElement>();
  // Keeps the words in place while the message fades away.
  const said = useRef(tota.toast);
  if (tota.toast) said.current = tota.toast;
  const scroll = useRef<HTMLDivElement>(null);
  const { config, workspace: ws, runs, paused } = tota;

  const go = (v: View) => {
    setAsking(false);
    setFinding(false);
    setView(v);
    setRunId(null);
    setPr(null);
  };
  const settings = (tab: SettingsTab, row?: string) => {
    setSettingsTab(tab);
    go('settings');
    if (row) setRow(row);
  };
  const connect = (id: InboxSource) => {
    setSource(id);
    settings('integrations');
  };
  // A file dropped beside the message box would open in place of the app.
  useEffect(() => {
    const keep = (e: DragEvent) => e.dataTransfer?.types.includes('Files') && e.preventDefault();
    window.addEventListener('dragover', keep);
    window.addEventListener('drop', keep);
    return () => {
      window.removeEventListener('dragover', keep);
      window.removeEventListener('drop', keep);
    };
  }, []);
  // Shows the setting that was searched for. It may need a moment to be there.
  const [row, setRow] = useState<string | null>(null);
  useEffect(() => {
    if (!row) return;
    let tries = 0;
    const look = window.setInterval(() => {
      const el = document.querySelector<HTMLElement>(`[data-setting="${CSS.escape(row)}"]`);
      if (el) {
        el.scrollIntoView({ block: 'center' });
        el.classList.add('found');
        window.setTimeout(() => el.classList.remove('found'), 1600);
      }
      if (el || ++tries > 20) {
        window.clearInterval(look);
        setRow(null);
      }
    }, 50);
    return () => window.clearInterval(look);
  }, [row]);
  const hasProject = useRef(false);
  hasProject.current = !!ws?.exists;
  const openProject = async (path: string, tab: ProjectTab = 'overview') => {
    go('project');
    setProject({ path, tab });
    let found: string | null | undefined;
    await tota.attempt(async () => (found = await tota.openWorkspace(path)));
    // It may be part of a larger repository, or gone. If something was opened since, that one says so.
    if (found !== undefined) setProject((now) => (now?.path === path ? { ...now, path: found ?? path, missing: !found } : now));
    return !!found;
  };
  const shared = (path: string) => void openProject(path, 'settings').then((found) => found && setRow(SHARED_ROW));
  /** Asks for a folder and opens it. False when cancelled or it could not be opened. */
  const pick = async () => {
    let path: string | null = null;
    await tota.attempt(async () => (path = await api.pickFolder()));
    return !!path && openProject(path);
  };
  const remove = async (path: string) => {
    if (project?.path === path && view === 'project') go('today');
    if (await tota.removeProject(path)) tota.say(`${baseName(path)} was removed from Tota. Its folder is untouched`);
  };
  const newTask = () => {
    setFinding(false);
    setUnder(null);
    // A task needs a project, so without one this asks for the folder first.
    if (hasProject.current) setAsking(true);
    else void pick().then((opened) => opened && setAsking(true));
  };

  /** A thread below a task. It starts out in the same project, and can go to any other. */
  const subThread = (r: Run) =>
    void tota.attempt(async () => {
      await tota.openWorkspace(r.workspace);
      setUnder(r.id);
      setAsking(true);
    });

  // The shortcut is set up once, and must not keep using the first render's version.
  const latestNewTask = useRef(newTask);
  latestNewTask.current = newTask;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.metaKey || e.ctrlKey)) return;
      const k = e.key.toLowerCase();
      if (k === 'k') {
        setAsking(false);
        setFinding((on) => !on);
      } else if (k === 'n') latestNewTask.current();
      else if (k === ',') go('settings');
      else if (k === '1') go('today');
      else if (k === '2') go('routines');
      else return;
      e.preventDefault();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);
  // What was chosen in the menu bar, maybe while this was still loading.
  const loaded = !!config;
  useEffect(() => {
    if (!loaded) return;
    const look = () =>
      void api.wanted().then((what) => {
        if (what === 'new') latestNewTask.current();
        else if (what) {
          setAsking(false);
          setPr(null);
          setRunId(what.run);
        }
      }).catch(() => {});
    look();
    const sub = listen('tota:wanted', look);
    window.addEventListener('focus', look);
    return () => {
      void sub.then((off) => off());
      window.removeEventListener('focus', look);
    };
  }, [loaded]);
  useEffect(() => {
    if (!runId) scroll.current?.scrollTo(0, 0);
  }, [view, runId, pr, project?.path, project?.tab]);

  if (tota.fatal) return <div className="splash">Tota could not start: {tota.fatal}</div>;
  if (!config) return <div className="splash" data-tauri-drag-region />;

  const run = runs.find((r) => r.id === runId) ?? null;
  const needs = sortNeeds(runs.filter(needsYou));
  const active = runs.filter((r) => isActive(r.status) && !inLine(r));
  const working = active.filter((r) => !needsYou(r) && !inLine(r));
  const queue = [...new Set(runs.filter(inLine).map((r) => r.workspace))].flatMap((w) => queueOf(runs, w));
  const projects = config.recentWorkspaces;
  const inProject = view === 'project' ? project : null;
  // An open task or pull request shows which project it is in.
  const current = run?.workspace ?? pr?.workspace ?? inProject?.path;

  const nav = (id: View, name: string, icon: React.ReactNode, count?: number) => (
    <button className="nav" aria-current={view === id && !run && !pr ? 'page' : undefined} onClick={() => go(id)}>
      {icon}
      {name}
      {!!count && (
        <span key={count} className="nav-count">
          {count}
        </span>
      )}
    </button>
  );

  const key = tota.boot?.platform === 'macos' ? '⌘' : 'Ctrl ';
  const stopAll = (
    <button className="stop-all" title="Stop every running task and pause routines until you resume" onClick={() => void tota.setPaused(true)}>
      <CircleStop size={13} />
      Stop all
    </button>
  );
  // A dialog covers and silences the rest of the page, so while one is open the message goes inside it.
  const toast = (
    <div className={`toast ${tota.toast ? 'show' : ''} ${said.current?.bad ? 'bad' : ''}`} role="status">
      {said.current && (said.current.bad ? <AlertTriangle size={15} /> : <Check size={15} />)}
      <span>{said.current?.text}</span>
    </div>
  );

  return (
    <div className="shell">
      <aside className="sidebar">
        <div className="drag" data-tauri-drag-region />
        <button className="new-task" onClick={newTask}>
          <Plus size={16} />
          New task
          <kbd>{key}N</kbd>
        </button>
        <button className="nav find" onClick={() => setFinding(true)}>
          <Glass size={16} />
          Search
          <kbd>{key}K</kbd>
        </button>
        <nav ref={pages}>
          {nav('today', 'Today', <Sun size={16} className="nav-today" />, needs.length)}
          {nav('routines', 'Routines', <Repeat size={16} className="nav-routines" />)}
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
            const waiting = needs.filter((r) => r.workspace === p).length;
            return (
              <div key={p} className="project">
                <button className="side-run" aria-current={current === p ? 'page' : undefined} title={p} onClick={() => void openProject(p)}>
                  <Folder size={14} className={`ink-${hueOf(p)}`} />
                  <span>{baseName(p)}</span>
                  {waiting > 0 ? <span className="dot amber" role="img" aria-label={`${waiting} waiting for you`} title={`${waiting} waiting for you`} /> : here.length > 0 && <span className="spinner" title={`${here.length} in progress`} />}
                </button>
                {here.length === 0 && (
                  <button
                    className="project-hide"
                    aria-label={`Remove ${baseName(p)}`}
                    title="Remove from Tota. The folder stays"
                    onClick={() => void remove(p)}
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
        {needs.length + working.length + queue.length > 0 && (
          <div className="side-runs">
            <SideRuns title="Waiting for you" runs={needs.map((r) => ({ run: r, depth: 0 }))} at={runId} onOpen={setRunId} onMore={() => go('today')}>
              {working.length === 0 && active.length > 0 && stopAll}
            </SideRuns>
            <SideRuns title="Working" runs={nested(working)} at={runId} onOpen={setRunId} onMore={() => go('today')}>
              {stopAll}
            </SideRuns>
            <SideRuns title="Up next" runs={queue.map((r) => ({ run: r, depth: 0 }))} at={runId} onOpen={setRunId} onMore={() => go('today')} />
          </div>
        )}
        <div className="side-foot">
          {nav('settings', 'Settings', <Settings size={16} className="nav-settings" />, signIns(tota))}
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
          {!ws?.exists && !run && !pr && view === 'today' && runs.length === 0 ? (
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
            <RunView key={run.id} run={run} tota={tota} onBack={() => setRunId(null)} onStarted={setRunId} onSub={() => subThread(run)} onPr={(p) => { setRunId(null); setPr(p); }} onSettings={() => settings('agent')} />
          ) : pr ? (
            <PullRequest key={pr.url} of={pr} tota={tota} onBack={() => setPr(null)} onOpen={setRunId} />
          ) : view === 'today' ? (
            <Today
              onPr={setPr}
              tota={tota}
              onOpen={setRunId}
              onSettings={() => settings('agent')}
              onCalendar={() => connect('calendar')}
              onAll={() => settings('activity')}
              onShared={shared}
            />
          ) : inProject ? (
            <ProjectView
              key={inProject.path}
              tota={tota}
              path={inProject.path}
              tab={inProject.tab}
              onTab={(tab) => setProject({ ...inProject, tab })}
              missing={!!inProject.missing}
              onRemove={() => void remove(inProject.path)}
              onOpen={setRunId}
              onPr={setPr}
              onSettings={() => settings('agent')}
              onAutomation={() => settings('automation')}
              onConnect={connect}
              onShared={shared}
            />
          ) : view === 'routines' ? (
            <RoutinesView tota={tota} onOpen={setRunId} onConnect={connect} />
          ) : (
            <SettingsView tota={tota} tab={settingsTab} onTab={setSettingsTab} source={source} onSource={setSource} onOpen={setRunId} onProject={(p) => void openProject(p, 'settings')} />
          )}
        </div>
        {(run || (!pr && ((view === 'today' && ws?.exists) || (inProject && !inProject.missing && ['overview', 'inbox', 'tasks'].includes(inProject.tab))))) && (
          <Composer slim tota={tota} run={run} project={inProject?.path} onStarted={(id, queued) => !queued && setRunId(id)} drafts={drafts} />
        )}
      </main>

      {asking && (
        <NewTask title={under ? 'New sub-thread' : 'New task'} onClose={() => setAsking(false)}>
          <Composer
            tota={tota}
            run={null}
            parent={under}
            project={!under && inProject && !inProject.missing ? inProject.path : null}
            drafts={drafts}
            onStarted={(id, queued) => {
              setAsking(false);
              if (!queued) setRunId(id);
            }}
          />
          {toast}
        </NewTask>
      )}
      {finding && (
        <Search
          tota={tota}
          onClose={() => setFinding(false)}
          goes={{
            task: setRunId,
            pr: (p) => { setRunId(null); setPr(p); },
            project: (p) => void openProject(p),
            settings,
            today: () => go('today'),
            routines: () => go('routines'),
            newTask,
            openFolder: () => void pick(),
          }}
        />
      )}
      {!asking && toast}
    </div>
  );
}

const SHOWN = 5;

/** A few tasks in the sidebar. The rest is on Today. */
function SideRuns({ title, runs, at, onOpen, onMore, children }: { title: string; runs: { run: Run; depth: number }[]; at: string | null; onOpen: (id: string) => void; onMore: () => void; children?: React.ReactNode }) {
  if (!runs.length) return null;
  // One more line says as much as "1 more".
  const shown = runs.length > SHOWN + 1 ? runs.slice(0, SHOWN) : runs;
  return (
    <>
      <div className="side-label">
        {title}
        {children}
      </div>
      {shown.map(({ run: r, depth }) => {
        const { icon: Icon, tone } = markOf(r);
        return (
          <button key={r.id} className={`side-run ${depth ? 'sub' : ''}`} aria-current={at === r.id ? 'page' : undefined} onClick={() => onOpen(r.id)}>
            {Icon ? <Icon size={14} className={`ink-${tone || 'plain'}`} aria-label={statusText(r)} /> : <span className="spinner" />}
            <span title={`${r.title} (${baseName(r.workspace)})`}>{r.title}</span>
          </button>
        );
      })}
      {runs.length > shown.length && (
        <button className="side-run more" onClick={onMore}>
          <span>{runs.length - shown.length} more</span>
        </button>
      )}
    </>
  );
}

/** The new-task box over whatever page is open. Escape or a click outside closes it, and the text is kept. */
function NewTask({ title, onClose, children }: { title: string; onClose: () => void; children: React.ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    ref.current?.showModal();
    ref.current?.querySelector('textarea')?.focus();
  }, []);
  const close = () => {
    if (still()) return onClose();
    ref.current?.animate({ opacity: 0, transform: 'scale(0.97) translateY(-4px)' }, { duration: 130, easing: 'ease-in', fill: 'forwards' });
    window.setTimeout(onClose, 130);
  };
  return (
    <dialog ref={ref} className="new-task-box" aria-labelledby="new-task-title" onClose={onClose} onCancel={(e) => { e.preventDefault(); close(); }} onMouseDown={(e) => e.target === e.currentTarget && close()}>
      <div className="new-task-head">
        <h2 id="new-task-title">{title}</h2>
        <button className="btn icon" aria-label="Close" onClick={close}>
          <X size={15} />
        </button>
      </div>
      {children}
    </dialog>
  );
}
