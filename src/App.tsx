import React, { useCallback, useEffect, useRef, useState } from 'react';
import {
  Check,
  FolderOpen,
  GitBranch,
  GitPullRequest,
  MessageSquare,
  Play,
  Plus,
  RefreshCw,
  Settings,
  Square,
  Sun,
  Terminal,
} from 'lucide-react';
import {
  createGithubPr,
  fetchBacklotSnapshot,
  getHarnessStatus,
  getPiConfig,
  inspectWorkspace,
  loadAppState,
  onHarnessEvent,
  pickWorkspaceFolder,
  postBacklotSlack,
  saveAppState,
  sendHarnessFollowup,
  startHarnessRun,
  stopAllHarnessRuns,
  stopHarnessRun,
  type BacklotSnapshot,
  type HarnessStatus,
  type PersistedRun,
  type PiConfig,
  type TotaState,
  type WorkspaceSnapshot,
} from './lib/bridge';
import SettingsView, { type SettingsTab } from './components/SettingsView';

type ViewId = 'today' | 'sessions' | 'routines' | 'settings';
type CommandMode = 'code' | 'review' | 'ask';

function formatTimeAgo(ts: number): string {
  const sec = Math.max(1, Math.floor((Date.now() - ts) / 1000));
  if (sec < 60) return `${sec}s ago`;
  const min = Math.floor(sec / 60);
  if (min < 60) return `${min}m ago`;
  const hr = Math.floor(min / 60);
  if (hr < 24) return `${hr}h ago`;
  return `${Math.floor(hr / 24)}d ago`;
}

function renderDiffLines(diff: string) {
  if (!diff.trim()) {
    return (
      <div style={{ padding: '14px 16px', color: 'var(--ink-3)', fontFamily: 'var(--font-sans)' }}>
        Working tree is clean — no uncommitted diff yet.
      </div>
    );
  }
  return diff.split('\n').map((line, i) => {
    const cls =
      line.startsWith('+') && !line.startsWith('+++')
        ? 'c-line add'
        : line.startsWith('-') && !line.startsWith('---')
          ? 'c-line del'
          : 'c-line';
    return (
      <div key={i} className={cls}>
        {line || ' '}
      </div>
    );
  });
}

export default function App() {
  const [view, setView] = useState<ViewId>('today');
  const [settingsTab, setSettingsTab] = useState<SettingsTab>('pi');

  const [harness, setHarness] = useState<HarnessStatus>({ name: 'pi', available: false, cwd: '.' });
  const [piConfig, setPiConfig] = useState<PiConfig | null>(null);
  const [state, setState] = useState<TotaState | null>(null);
  const [workspace, setWorkspace] = useState<WorkspaceSnapshot | null>(null);
  const [backlot, setBacklot] = useState<BacklotSnapshot | null>(null);
  const [refreshing, setRefreshing] = useState(false);

  const [selectedRunId, setSelectedRunId] = useState<string | null>(null);
  const [fleetPaused, setFleetPaused] = useState(false);

  // Command bar
  const [cmdMode, setCmdMode] = useState<CommandMode>('code');
  const [cmdInput, setCmdInput] = useState('');
  const cmdRef = useRef<HTMLInputElement>(null);

  // PR creation form
  const [showPrForm, setShowPrForm] = useState(false);
  const [prTitle, setPrTitle] = useState('');
  const [prBody, setPrBody] = useState('');
  const [prDraft, setPrDraft] = useState(true);
  const [prSubmitting, setPrSubmitting] = useState(false);

  // New routine form
  const [showRoutineForm, setShowRoutineForm] = useState(false);
  const [newRoutineTitle, setNewRoutineTitle] = useState('');
  const [newRoutineSource, setNewRoutineSource] = useState('Slack');
  const [newRoutineInstruction, setNewRoutineInstruction] = useState('');

  // Toast
  const [toast, setToast] = useState<string | null>(null);
  const toastTimer = useRef<number | null>(null);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    if (toastTimer.current) window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 2800);
  }, []);

  const persist = useCallback((updater: (prev: TotaState) => TotaState) => {
    setState((prev) => {
      if (!prev) return prev;
      const next = updater(prev);
      void saveAppState(next);
      return next;
    });
  }, []);

  const openSettings = (tab: SettingsTab) => {
    setSettingsTab(tab);
    setView('settings');
  };

  const refreshAll = useCallback(
    async (cwdOverride?: string, urlOverride?: string, tokenOverride?: string) => {
      setRefreshing(true);
      try {
        const cwd = cwdOverride ?? state?.activeWorkspace ?? harness.cwd;
        const url = urlOverride ?? state?.backlotUrl ?? 'http://127.0.0.1:8000';
        const token = tokenOverride ?? state?.backlotToken ?? 'admin-service-token';

        const [h, pc, snap, bl] = await Promise.all([
          getHarnessStatus(),
          getPiConfig(),
          inspectWorkspace(cwd),
          fetchBacklotSnapshot(url, token),
        ]);
        setHarness(h);
        setPiConfig(pc);
        setWorkspace(snap);
        setBacklot(bl);
      } finally {
        setRefreshing(false);
      }
    },
    [harness.cwd, state?.activeWorkspace, state?.backlotToken, state?.backlotUrl],
  );

  // Initial boot
  useEffect(() => {
    let mounted = true;
    (async () => {
      const [h, pc, loaded] = await Promise.all([
        getHarnessStatus(),
        getPiConfig(),
        loadAppState(),
      ]);
      if (!mounted) return;
      setHarness(h);
      setPiConfig(pc);

      const initialCwd =
        loaded.activeWorkspace && loaded.activeWorkspace !== '.' ? loaded.activeWorkspace : h.cwd;
      const [snap, bl] = await Promise.all([
        inspectWorkspace(initialCwd),
        fetchBacklotSnapshot(loaded.backlotUrl, loaded.backlotToken),
      ]);
      if (!mounted) return;

      const normalized: TotaState = {
        ...loaded,
        activeWorkspace: snap.path,
        recentWorkspaces: loaded.recentWorkspaces.includes(snap.path)
          ? loaded.recentWorkspaces
          : [snap.path, ...loaded.recentWorkspaces].slice(0, 6),
      };
      setState(normalized);
      setPrDraft(normalized.githubDraftDefault);
      setWorkspace(snap);
      setBacklot(bl);
      if (normalized.runs.length > 0) {
        setSelectedRunId(normalized.runs[0].id);
      }
    })();

    return () => {
      mounted = false;
    };
  }, []);

  // Listen to real `pi --mode rpc` events & keyboard shortcuts (⌘K, ⌘,)
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void onHarnessEvent((ev) => {
      persist((prev) => {
        const runs: PersistedRun[] = prev.runs.map((run): PersistedRun => {
          if (run.id !== ev.runId) return run;

          if (ev.type === 'text_delta' && ev.text) {
            const msgs = [...run.messages];
            const last = msgs[msgs.length - 1];
            if (last && last.role === 'tota') {
              msgs[msgs.length - 1] = { ...last, text: last.text + ev.text };
            } else {
              msgs.push({
                id: `tota-${ev.timestamp}`,
                role: 'tota',
                text: ev.text,
                meta: 'pi --mode rpc',
              });
            }
            return { ...run, status: 'running', messages: msgs };
          }

          if (ev.type === 'tool_start') {
            return {
              ...run,
              status: 'running',
              messages: [
                ...run.messages,
                {
                  id: `tool-${ev.timestamp}-${Math.random()}`,
                  role: 'tool',
                  toolName: ev.toolName ?? 'tool',
                  text: ev.text ?? '',
                },
              ],
            };
          }

          if (ev.type === 'turn_end') {
            void inspectWorkspace(run.workspace).then(setWorkspace);
            return { ...run, status: run.status === 'error' ? 'error' : 'done' };
          }

          if (ev.type === 'stopped') {
            void inspectWorkspace(run.workspace).then(setWorkspace);
            return { ...run, status: run.status === 'running' ? 'stopped' : run.status };
          }

          if (ev.type === 'error' && ev.text) {
            return {
              ...run,
              status: 'error',
              messages: [
                ...run.messages,
                {
                  id: `err-${ev.timestamp}`,
                  role: 'error',
                  text: ev.text,
                },
              ],
            };
          }

          return run;
        });
        return { ...prev, runs };
      });
    }).then((fn) => {
      unlisten = fn;
    });

    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        cmdRef.current?.focus();
      } else if ((e.metaKey || e.ctrlKey) && e.key === ',') {
        e.preventDefault();
        setView('settings');
      }
    };
    window.addEventListener('keydown', onKeyDown);

    return () => {
      unlisten?.();
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [persist]);

  const handlePickFolder = async () => {
    const picked = await pickWorkspaceFolder();
    if (!picked) return;
    const snap = await inspectWorkspace(picked);
    persist((prev) => ({
      ...prev,
      activeWorkspace: snap.path,
      recentWorkspaces: [snap.path, ...prev.recentWorkspaces.filter((p) => p !== snap.path)].slice(0, 6),
    }));
    setWorkspace(snap);
    showToast(`Switched workspace to ${snap.name}`);
  };

  const launchPiTask = async (prompt: string, mode: CommandMode, title?: string) => {
    if (!state) return;
    if (fleetPaused) {
      showToast('Agents are paused — click Resume first');
      return;
    }

    const cwd = workspace?.path ?? state.activeWorkspace;
    const runId = `run-${Date.now()}`;
    const memoryContext =
      state.memory.length > 0
        ? `\n\nTeam rules to follow:\n${state.memory.map((m) => `- ${m.rule}`).join('\n')}\n\n`
        : '';

    const newRun: PersistedRun = {
      id: runId,
      title: title ?? (prompt.length > 68 ? prompt.slice(0, 68) + '…' : prompt),
      mode,
      workspace: cwd,
      status: harness.available ? 'running' : 'error',
      createdAt: Date.now(),
      shaAtRun: workspace?.headSha,
      messages: [
        {
          id: `u-${Date.now()}`,
          role: 'me',
          text: prompt,
          meta: `${mode.toUpperCase()} · ${workspace?.name ?? cwd}`,
        },
      ],
    };

    persist((prev) => ({ ...prev, runs: [newRun, ...prev.runs].slice(0, 40) }));
    setSelectedRunId(runId);
    setView('sessions');

    if (!harness.available) {
      persist((prev) => ({
        ...prev,
        runs: prev.runs.map((r) =>
          r.id === runId
            ? {
                ...r,
                status: 'error',
                messages: [
                  ...r.messages,
                  {
                    id: `e-${Date.now()}`,
                    role: 'error',
                    text: 'pi CLI not found. Open Settings (⌘,) → pi Harness to check your installation.',
                  },
                ],
              }
            : r,
        ),
      }));
      return;
    }

    try {
      await startHarnessRun({
        runId,
        prompt: `${prompt}${memoryContext}`,
        cwd,
        mode,
        provider: piConfig?.defaultProvider || undefined,
        model: piConfig?.defaultModel || undefined,
        thinkingLevel: piConfig?.defaultThinkingLevel || undefined,
      });
      showToast(`Started pi (${mode}) in ${workspace?.name ?? cwd}`);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      persist((prev) => ({
        ...prev,
        runs: prev.runs.map((r) =>
          r.id === runId
            ? {
                ...r,
                status: 'error',
                messages: [...r.messages, { id: `e-${Date.now()}`, role: 'error', text: msg }],
              }
            : r,
        ),
      }));
    }
  };

  const handleCommandSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const text = cmdInput.trim();
    if (!text) return;
    setCmdInput('');

    const currentRun = state?.runs.find((r) => r.id === selectedRunId);
    if (view === 'sessions' && currentRun && harness.available) {
      persist((prev) => ({
        ...prev,
        runs: prev.runs.map((r) =>
          r.id === currentRun.id
            ? {
                ...r,
                status: 'running',
                messages: [
                  ...r.messages,
                  { id: `u-${Date.now()}`, role: 'me', text, meta: 'Follow-up' },
                ],
              }
            : r,
        ),
      }));
      try {
        await sendHarnessFollowup(currentRun.id, text);
        return;
      } catch {
        await startHarnessRun({
          runId: currentRun.id,
          prompt: text,
          cwd: currentRun.workspace,
          mode: currentRun.mode,
          provider: piConfig?.defaultProvider || undefined,
          model: piConfig?.defaultModel || undefined,
          thinkingLevel: piConfig?.defaultThinkingLevel || undefined,
        });
        return;
      }
    }

    await launchPiTask(text, cmdMode);
  };

  const handleStopRun = async (runId: string) => {
    await stopHarnessRun(runId);
    persist((prev) => ({
      ...prev,
      runs: prev.runs.map((r) => (r.id === runId ? { ...r, status: 'stopped' } : r)),
    }));
    showToast('Stopped pi worker');
  };

  const handlePauseAll = async () => {
    const next = !fleetPaused;
    setFleetPaused(next);
    if (next) {
      await stopAllHarnessRuns();
      persist((prev) => ({
        ...prev,
        runs: prev.runs.map((r) => (r.status === 'running' ? { ...r, status: 'stopped' } : r)),
      }));
      showToast('Paused fleet and terminated active pi processes');
    } else {
      showToast('Resumed fleet');
    }
  };

  const handleCreatePr = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!workspace || !prTitle.trim()) return;
    setPrSubmitting(true);
    try {
      const url = await createGithubPr(workspace.path, prTitle.trim(), prBody.trim(), prDraft);
      setShowPrForm(false);
      setPrTitle('');
      setPrBody('');
      await refreshAll(workspace.path);
      showToast(`Created PR: ${url}`);
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    } finally {
      setPrSubmitting(false);
    }
  };

  const handleAddRoutine = (e: React.FormEvent) => {
    e.preventDefault();
    if (!newRoutineTitle.trim() || !newRoutineInstruction.trim()) return;
    persist((prev) => ({
      ...prev,
      routines: [
        {
          id: `r-${Date.now()}`,
          title: newRoutineTitle.trim(),
          triggerSource: newRoutineSource,
          instruction: newRoutineInstruction.trim(),
          enabled: true,
          shadowMode: false,
        },
        ...prev.routines,
      ],
    }));
    setNewRoutineTitle('');
    setNewRoutineInstruction('');
    setShowRoutineForm(false);
    showToast('Added routine');
  };

  const runs = state?.runs ?? [];
  const activeRuns = runs.filter((r) => r.status === 'running');
  const selectedRun = runs.find((r) => r.id === selectedRunId) ?? runs[0] ?? null;
  const modeLabel = cmdMode === 'code' ? 'Code ▾' : cmdMode === 'review' ? 'Review PR ▾' : 'Ask ▾';

  return (
    <div className="app-shell">
      <div className="drag-bar" data-tauri-drag-region />

      {/* Warm Arc-style Sidebar — Work on top, Settings pinned cleanly at bottom */}
      <aside className="sidebar">
        <div className="brand-row">
          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 8 }}>
            <svg width="24" height="24" viewBox="0 0 64 64" fill="none" aria-hidden="true">
              <rect width="64" height="64" rx="15" fill="#113328" />
              <path d="M22 42L13 54C12.4 54.8 13.3 55.8 14.2 55.3L28 47L22 42Z" fill="#0F5B3D" />
              <path d="M42 23L47 25.5C46 27.6 44 28.4 42 27.5V23Z" fill="#B52B1E" />
              <path d="M42 16.5C47.6 16.5 52 20.2 52.3 26.2C52.4 27.8 51.5 29.1 50.4 29.8C49.9 26.9 47.8 24.8 44.4 24.3L41.8 23.8L42 16.5Z" fill="#F0533A" />
              <path d="M18.8 44.5C18.8 28.5 24.5 13.4 35.9 12.2C40.8 11.7 44.3 14.9 44.3 19.9C44.3 22.4 43.5 24.6 42.3 26.6C43.5 29.6 42.9 34.6 38.8 39.2L29.3 47.8C24.5 51.3 18.8 49.3 18.8 44.5Z" fill="#29C777" />
              <path d="M21.4 43C21.4 33 27 25.9 34.6 24.8C36.6 24.5 38.3 26.1 37.6 28.3C35.8 34 30.3 41 23.1 44.9C22 45.5 21.4 44.5 21.4 43Z" fill="#136E47" />
              <circle cx="37.2" cy="18.5" r="2.2" fill="#091913" />
              <circle cx="37.9" cy="17.8" r="0.7" fill="#FFFFFF" />
            </svg>
            <span className="brand-name">Tota</span>
          </span>
          <button
            className={`harness-chip ${harness.available ? 'live' : ''}`}
            onClick={() => openSettings('pi')}
            title="Configure pi harness"
          >
            {piConfig?.defaultProvider ? piConfig.defaultProvider : harness.available ? 'pi' : 'pi missing'}
          </button>
        </div>

        {/* Workspace Switcher */}
        <button className="workspace-btn" onClick={handlePickFolder} title={workspace?.path ?? ''}>
          <div style={{ minWidth: 0 }}>
            <div
              style={{
                fontWeight: 600,
                fontSize: 12.5,
                whiteSpace: 'nowrap',
                overflow: 'hidden',
                textOverflow: 'ellipsis',
              }}
            >
              {workspace?.name ?? 'Loading…'}
            </div>
            <div
              className="mono"
              style={{
                fontSize: 11,
                color: 'var(--ink-3)',
                display: 'flex',
                alignItems: 'center',
                gap: 4,
              }}
            >
              <GitBranch size={11} />
              {workspace?.branch ?? 'not a git repo'}
            </div>
          </div>
          <FolderOpen size={14} color="var(--ink-2)" />
        </button>

        {/* Primary Action */}
        <button
          className="compose-pill"
          onClick={() => {
            setSelectedRunId(null);
            cmdRef.current?.focus();
          }}
        >
          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 10, minWidth: 0 }}>
            <Plus size={16} strokeWidth={2.1} />
            <span>New task</span>
          </span>
          <span className="compose-kbd">⌘K</span>
        </button>

        {/* Work Navigation */}
        <nav className="nav-section">
          <button
            className={`nav-item ${view === 'today' ? 'active' : ''}`}
            onClick={() => setView('today')}
          >
            <span className="nav-item-left">
              <Sun size={16} strokeWidth={1.9} color="#D98A1B" />
              Today
            </span>
            <span className={`nav-count ${(workspace?.changes.length ?? 0) > 0 ? 'attention' : ''}`}>
              {workspace?.changes.length ?? 0}
            </span>
          </button>

          <button
            className={`nav-item ${view === 'sessions' ? 'active' : ''}`}
            onClick={() => setView('sessions')}
          >
            <span className="nav-item-left">
              <MessageSquare size={16} strokeWidth={1.9} color="var(--accent)" />
              Sessions
            </span>
            <span className="nav-count">{runs.length}</span>
          </button>

          <button
            className={`nav-item ${view === 'routines' ? 'active' : ''}`}
            onClick={() => setView('routines')}
          >
            <span className="nav-item-left">
              <RefreshCw size={16} strokeWidth={1.9} color="var(--sage)" />
              Routines
            </span>
            <span className="nav-count">{state?.routines.length ?? 0}</span>
          </button>
        </nav>

        <div className="sidebar-divider" />

        {/* Live tool status shortcuts straight to their Settings tab */}
        <div className="nav-section">
          <div className="space-label">Tools</div>
          <div className="tool-row" onClick={() => openSettings('pi')}>
            <span>pi ({piConfig?.defaultProvider || 'unset'})</span>
            <span className={harness.available ? 'dot-live' : 'dot-off'} />
          </div>
          <div className="tool-row" onClick={() => openSettings('slack')}>
            <span>Slack</span>
            <span className={backlot?.connected ? 'dot-live' : 'dot-off'} />
          </div>
          <div className="tool-row" onClick={() => openSettings('linear')}>
            <span>Linear</span>
            <span className={backlot?.connected ? 'dot-live' : 'dot-off'} />
          </div>
          <div className="tool-row" onClick={() => openSettings('github')}>
            <span>GitHub</span>
            <span className={workspace?.ghAvailable || backlot?.connected ? 'dot-live' : 'dot-off'} />
          </div>
        </div>

        {/* Bottom: Classic Mac Settings (⌘,) + Fleet Pause */}
        <div className="sidebar-bottom">
          <button
            className={`nav-item ${view === 'settings' ? 'active' : ''}`}
            onClick={() => setView('settings')}
          >
            <span className="nav-item-left">
              <Settings size={15} strokeWidth={1.9} color="var(--ink-2)" />
              Settings
            </span>
            <span className="mono" style={{ fontSize: 11, color: 'var(--ink-3)' }}>
              ⌘,
            </span>
          </button>

          <div className="fleet-pill">
            <span>{fleetPaused ? 'Fleet paused' : `${activeRuns.length} running`}</span>
            <button
              className={`pause-toggle ${fleetPaused ? 'paused' : ''}`}
              onClick={handlePauseAll}
            >
              {fleetPaused ? 'Resume' : 'Pause'}
            </button>
          </div>
        </div>
      </aside>

      {/* Floating White Inset Canvas */}
      <main className="canvas">
        {fleetPaused && (
          <div className="paused-ribbon">
            <span>All agents are paused. Active pi workers were stopped cleanly.</span>
            <button className="btn-calm sm" onClick={handlePauseAll}>
              Resume
            </button>
          </div>
        )}

        <div className="canvas-scroll">
          <div className="content-col">
            {/* ==================================================
                VIEW 1: TODAY
                ================================================== */}
            {view === 'today' && (
              <section>
                <div className="page-head">
                  <div>
                    <h1 className="page-h1">Today</h1>
                    <p className="page-sub">
                      {workspace
                        ? `${workspace.name} (${workspace.branch ?? 'no git'}) · ${workspace.changes.length} local changes · ${backlot?.issues.length ?? 0} Linear issues`
                        : 'Inspecting workspace…'}
                    </p>
                  </div>
                  <div style={{ display: 'flex', gap: 8 }}>
                    <button
                      className="btn-calm"
                      disabled={refreshing}
                      onClick={() => void refreshAll()}
                    >
                      <RefreshCw size={13} />
                      {refreshing ? 'Refreshing…' : 'Refresh'}
                    </button>
                    {workspace?.ghAvailable && workspace.changes.length > 0 && (
                      <button className="btn-calm primary" onClick={() => setShowPrForm((v) => !v)}>
                        <GitPullRequest size={14} />
                        Create PR
                      </button>
                    )}
                  </div>
                </div>

                {showPrForm && (
                  <form className="calm-card" onSubmit={handleCreatePr} style={{ marginBottom: 20 }}>
                    <div style={{ fontWeight: 600, marginBottom: 10 }}>
                      Create Pull Request on {workspace?.name} ({workspace?.branch})
                    </div>
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                      <input
                        className="field-input"
                        placeholder="Pull request title"
                        value={prTitle}
                        onChange={(e) => setPrTitle(e.target.value)}
                        required
                      />
                      <textarea
                        className="field-textarea"
                        style={{ minHeight: 88, fontFamily: 'var(--font-sans)' }}
                        placeholder="Summary of changes and test verification…"
                        value={prBody}
                        onChange={(e) => setPrBody(e.target.value)}
                      />
                      <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                        <label style={{ display: 'flex', alignItems: 'center', gap: 7, fontSize: 13 }}>
                          <input
                            type="checkbox"
                            checked={prDraft}
                            onChange={(e) => setPrDraft(e.target.checked)}
                          />
                          Open as Draft PR
                        </label>
                        <div style={{ display: 'flex', gap: 8 }}>
                          <button type="button" className="btn-calm" onClick={() => setShowPrForm(false)}>
                            Cancel
                          </button>
                          <button type="submit" className="btn-calm primary" disabled={prSubmitting}>
                            {prSubmitting ? 'Opening…' : 'Open PR via gh'}
                          </button>
                        </div>
                      </div>
                    </div>
                  </form>
                )}

                {/* Local Changes */}
                <div className="section-title">
                  <span>Local changes ({workspace?.changes.length ?? 0})</span>
                  {workspace?.headSha && <span className="mono">HEAD {workspace.headSha}</span>}
                </div>

                {workspace && workspace.changes.length > 0 ? (
                  <div className="task-item expanded" style={{ margin: '6px 0 18px' }}>
                    <div style={{ padding: '10px 14px 4px' }}>
                      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, marginBottom: 12 }}>
                        {workspace.changes.map((c) => (
                          <span key={c.path} className="soft-tag mono">
                            <strong>{c.status || 'M'}</strong> {c.path}
                          </span>
                        ))}
                      </div>
                      <div className="code-sheet">
                        <div className="code-sheet-head">
                          <span>git diff · {workspace.name}</span>
                          <span>{workspace.branch}</span>
                        </div>
                        <div className="diff-scroll">{renderDiffLines(workspace.diff)}</div>
                      </div>
                      <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8 }}>
                        <button
                          className="btn-calm"
                          onClick={() =>
                            void launchPiTask(
                              'Review my current uncommitted git diff for bugs, edge cases, and missing tests.',
                              'review',
                              `Review local diff on ${workspace.branch ?? 'HEAD'}`,
                            )
                          }
                        >
                          Review diff with pi
                        </button>
                      </div>
                    </div>
                  </div>
                ) : (
                  <div className="calm-card" style={{ color: 'var(--ink-2)', fontSize: 13 }}>
                    Working tree is clean. Ask Tota below (<span className="mono">⌘K</span>) to start a task in{' '}
                    <span className="mono">{workspace?.name}</span>.
                  </div>
                )}

                {/* Live Linear Issues from Backlot */}
                <div className="section-title">
                  <span>Linear issues ({backlot?.issues.length ?? 0})</span>
                  <button className="btn-calm sm" onClick={() => openSettings('linear')}>
                    Configure
                  </button>
                </div>

                {backlot?.connected && backlot.issues.length > 0 ? (
                  <div className="feed-list">
                    {backlot.issues.slice(0, 6).map((issue) => (
                      <div className="feed-row" key={issue.id}>
                        <span className="feed-key">{issue.identifier}</span>
                        <div className="feed-main">
                          <div className="feed-title-line">
                            <span className="feed-title">{issue.title}</span>
                            <span
                              className={`soft-tag ${
                                issue.state.toLowerCase() === 'done' ? 'sage' : ''
                              }`}
                            >
                              {issue.state}
                            </span>
                          </div>
                          {issue.description && <div className="feed-desc">{issue.description}</div>}
                        </div>
                        <div className="feed-actions">
                          <button
                            className="btn-calm sm"
                            onClick={async () => {
                              const ch = backlot.channels[0];
                              if (!ch || !state) return;
                              try {
                                await postBacklotSlack(
                                  ch.id,
                                  `[Tota] Picked up Linear ${issue.identifier}: ${issue.title}`,
                                  undefined,
                                  state.backlotUrl,
                                  state.backlotToken,
                                );
                                showToast(`Posted ${issue.identifier} update to Slack #${ch.name}`);
                                await refreshAll();
                              } catch (err) {
                                showToast(err instanceof Error ? err.message : String(err));
                              }
                            }}
                          >
                            Post to Slack
                          </button>
                          <button
                            className="btn-calm subtle-accent sm"
                            onClick={() =>
                              void launchPiTask(
                                `Work on Linear issue ${issue.identifier}: "${issue.title}".\nDescription: ${issue.description}\nInspect the repo, propose a clear plan, and implement a clean fix with tests.`,
                                'code',
                                `${issue.identifier} · ${issue.title}`,
                              )
                            }
                          >
                            Solve with pi
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="calm-card" style={{ color: 'var(--ink-2)', fontSize: 13, marginBottom: 18 }}>
                    Connect Linear or start <span className="mono">docker compose up -d</span> in Settings.
                  </div>
                )}

                {/* Live Slack Messages from Backlot */}
                <div className="section-title">
                  <span>Slack messages ({backlot?.messages.length ?? 0})</span>
                  <button className="btn-calm sm" onClick={() => openSettings('slack')}>
                    Configure
                  </button>
                </div>

                {backlot?.connected && backlot.messages.length > 0 ? (
                  <div className="feed-list">
                    {backlot.messages.slice(0, 6).map((m) => (
                      <div className="feed-row slack" key={`${m.channelId}-${m.ts}`}>
                        <span className="feed-key">#{m.channelName}</span>
                        <div className="feed-main">
                          <div className="feed-title">{m.text}</div>
                          <div className="feed-desc mono" style={{ fontSize: 11.5 }}>
                            {m.user}
                          </div>
                        </div>
                        <div className="feed-actions">
                          <button
                            className="btn-calm sm"
                            onClick={async () => {
                              if (!state) return;
                              try {
                                await postBacklotSlack(
                                  m.channelId,
                                  'Tota acknowledged: picking this up now.',
                                  m.ts,
                                  state.backlotUrl,
                                  state.backlotToken,
                                );
                                showToast(`Replied in #${m.channelName}`);
                                await refreshAll();
                              } catch (err) {
                                showToast(err instanceof Error ? err.message : String(err));
                              }
                            }}
                          >
                            Reply
                          </button>
                          <button
                            className="btn-calm subtle-accent sm"
                            onClick={() =>
                              void launchPiTask(
                                `Triage this Slack message from #${m.channelName}: "${m.text}". Cross-check with the repository and suggest next steps or a fix.`,
                                'ask',
                                `Slack #${m.channelName} triage`,
                              )
                            }
                          >
                            Triage with pi
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="calm-card" style={{ color: 'var(--ink-2)', fontSize: 13, marginBottom: 18 }}>
                    No Slack messages synced yet.
                  </div>
                )}

                {/* Backlot & Local GitHub PRs */}
                {(workspace?.openPrs.length || backlot?.pullRequests.length) ? (
                  <>
                    <div className="section-title">
                      <span>GitHub Pull Requests</span>
                      <button className="btn-calm sm" onClick={() => openSettings('github')}>
                        Configure
                      </button>
                    </div>
                    <div className="feed-list">
                      {(workspace?.openPrs ?? []).map((pr) => (
                        <div className="feed-row" key={`gh-${pr.number}`}>
                          <span className="feed-key">#{pr.number}</span>
                          <div className="feed-main">
                            <div className="feed-title">{pr.title}</div>
                            <div className="feed-desc">
                              {pr.headRefName} · by {pr.author}
                            </div>
                          </div>
                          <div className="feed-actions">
                            <button
                              className="btn-calm subtle-accent sm"
                              onClick={() =>
                                void launchPiTask(
                                  `Run \`gh pr diff ${pr.number}\` and perform a thorough code review of PR #${pr.number} ("${pr.title}").`,
                                  'review',
                                  `Review PR #${pr.number}`,
                                )
                              }
                            >
                              Review with pi
                            </button>
                          </div>
                        </div>
                      ))}
                      {(backlot?.pullRequests ?? []).map((pr) => (
                        <div className="feed-row slack" key={`bl-${pr.repo}-${pr.number}`}>
                          <span className="feed-key">#{pr.number}</span>
                          <div className="feed-main">
                            <div className="feed-title-line">
                              <span className="feed-title">{pr.title}</span>
                              <span className="soft-tag">{pr.state}</span>
                            </div>
                            <div className="feed-desc mono">{pr.repo}</div>
                          </div>
                          <div className="feed-actions">
                            <button
                              className="btn-calm subtle-accent sm"
                              onClick={() =>
                                void launchPiTask(
                                  `Review Backlot PR ${pr.repo} #${pr.number}: "${pr.title}". Suggest improvements, edge cases, and test coverage.`,
                                  'review',
                                  `Review ${pr.repo} #${pr.number}`,
                                )
                              }
                            >
                              Review with pi
                            </button>
                          </div>
                        </div>
                      ))}
                    </div>
                  </>
                ) : null}
              </section>
            )}

            {/* ==================================================
                VIEW 2: SESSIONS
                ================================================== */}
            {view === 'sessions' && (
              <section>
                <div className="page-head">
                  <div>
                    <h1 className="page-h1">{selectedRun ? selectedRun.title : 'Sessions'}</h1>
                    <p className="page-sub">
                      {selectedRun
                        ? `${selectedRun.mode.toUpperCase()} · ${selectedRun.workspace} · ${selectedRun.status}`
                        : `Powered by pi (${piConfig?.defaultProvider || 'unconfigured'} / ${piConfig?.defaultModel || 'default'})`}
                    </p>
                  </div>
                  <div style={{ display: 'flex', gap: 8 }}>
                    {selectedRun?.status === 'running' && (
                      <button className="btn-calm" onClick={() => void handleStopRun(selectedRun.id)}>
                        <Square size={12} />
                        Stop
                      </button>
                    )}
                    <button className="btn-calm" onClick={() => openSettings('pi')}>
                      pi Settings
                    </button>
                    <button
                      className="btn-calm primary"
                      onClick={() => {
                        setSelectedRunId(null);
                        cmdRef.current?.focus();
                      }}
                    >
                      <Plus size={14} />
                      New session
                    </button>
                  </div>
                </div>

                {runs.length > 0 && (
                  <div className="session-pills">
                    {runs.slice(0, 8).map((r) => (
                      <button
                        key={r.id}
                        className={`session-pill ${selectedRun?.id === r.id ? 'active' : ''}`}
                        onClick={() => setSelectedRunId(r.id)}
                      >
                        {r.status === 'running' ? '● ' : ''}
                        {r.title.slice(0, 32)}
                      </button>
                    ))}
                  </div>
                )}

                {selectedRun ? (
                  <div>
                    {selectedRun.messages.map((m) =>
                      m.role === 'tool' ? (
                        <div key={m.id} className="tool-call-line">
                          <Terminal size={13} color="var(--accent)" />
                          <strong>{m.toolName}</strong>
                          <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>{m.text}</span>
                        </div>
                      ) : (
                        <div
                          key={m.id}
                          className={`chat-bubble ${m.role === 'me' ? 'me' : 'tota'}`}
                          style={
                            m.role === 'error'
                              ? { background: 'var(--coral-bg)', color: 'var(--coral)', border: 'none' }
                              : undefined
                          }
                        >
                          {m.meta && (
                            <div style={{ fontSize: 11.5, color: 'var(--ink-3)', marginBottom: 6 }}>
                              {m.meta}
                            </div>
                          )}
                          {m.text}
                          {m.role === 'error' && (
                            <div style={{ marginTop: 10 }}>
                              <button className="btn-calm sm" onClick={() => openSettings('pi')}>
                                Open pi Settings (⌘,)
                              </button>
                            </div>
                          )}
                        </div>
                      ),
                    )}

                    {selectedRun.status === 'running' && (
                      <div className="tool-call-line">
                        <span className="ring-icon running" style={{ width: 13, height: 13 }} />
                        <span>pi is working in {selectedRun.workspace}…</span>
                      </div>
                    )}
                  </div>
                ) : (
                  <div className="empty-state">
                    <div style={{ fontWeight: 600, color: 'var(--ink)', marginBottom: 6 }}>
                      Ready for a live pi session
                    </div>
                    <div style={{ fontSize: 13, marginBottom: 14 }}>
                      Type a prompt below, or open{' '}
                      <button
                        style={{ color: 'var(--accent)', fontWeight: 600 }}
                        onClick={() => openSettings('pi')}
                      >
                        Settings → pi Harness
                      </button>{' '}
                      to pick your provider, model, and API key.
                    </div>
                    <div style={{ display: 'flex', gap: 8, justifyContent: 'center', flexWrap: 'wrap' }}>
                      <button
                        className="btn-calm"
                        onClick={() =>
                          void launchPiTask(
                            'Summarize this repository structure, tech stack, and any obvious issues.',
                            'ask',
                            'Inspect repository architecture',
                          )
                        }
                      >
                        Inspect this repo
                      </button>
                    </div>
                  </div>
                )}
              </section>
            )}

            {/* ==================================================
                VIEW 3: ROUTINES
                ================================================== */}
            {view === 'routines' && (
              <section>
                <div className="page-head">
                  <div>
                    <h1 className="page-h1">Routines</h1>
                    <p className="page-sub">
                      Reusable autonomous instructions saved in <span className="mono">~/.tota/state.json</span>.
                    </p>
                  </div>
                  <button
                    className="btn-calm primary"
                    onClick={() => setShowRoutineForm((v) => !v)}
                  >
                    <Plus size={14} />
                    New routine
                  </button>
                </div>

                {showRoutineForm && (
                  <form className="calm-card" onSubmit={handleAddRoutine} style={{ marginBottom: 16 }}>
                    <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                      <div style={{ display: 'flex', gap: 8 }}>
                        <input
                          className="field-input"
                          placeholder="Routine title"
                          value={newRoutineTitle}
                          onChange={(e) => setNewRoutineTitle(e.target.value)}
                          required
                        />
                        <select
                          className="field-input"
                          style={{ width: 140 }}
                          value={newRoutineSource}
                          onChange={(e) => setNewRoutineSource(e.target.value)}
                        >
                          <option value="Slack">Slack</option>
                          <option value="Linear">Linear</option>
                          <option value="GitHub">GitHub</option>
                          <option value="Manual">Manual</option>
                        </select>
                      </div>
                      <textarea
                        className="field-textarea"
                        style={{ minHeight: 80, fontFamily: 'var(--font-sans)' }}
                        placeholder="Instruction for pi when this routine runs…"
                        value={newRoutineInstruction}
                        onChange={(e) => setNewRoutineInstruction(e.target.value)}
                        required
                      />
                      <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8 }}>
                        <button type="button" className="btn-calm" onClick={() => setShowRoutineForm(false)}>
                          Cancel
                        </button>
                        <button type="submit" className="btn-calm primary">
                          Save routine
                        </button>
                      </div>
                    </div>
                  </form>
                )}

                {(state?.routines ?? []).map((r) => (
                  <div className="calm-card" key={r.id}>
                    <div className="calm-card-row">
                      <div>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                          <strong style={{ fontSize: 14.5 }}>{r.title}</strong>
                          <span className="soft-tag">{r.triggerSource}</span>
                          {r.shadowMode && <span className="soft-tag blue">Shadow</span>}
                        </div>
                        <div style={{ fontSize: 13, color: 'var(--ink-2)', marginTop: 4 }}>
                          {r.instruction}
                        </div>
                      </div>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                        <button
                          className="btn-calm sm"
                          onClick={() => void launchPiTask(r.instruction, 'code', r.title)}
                        >
                          <Play size={11} />
                          Run now
                        </button>
                        <button
                          className={`toggle-pill ${r.enabled ? '' : 'off'}`}
                          onClick={() =>
                            persist((prev) => ({
                              ...prev,
                              routines: prev.routines.map((item) =>
                                item.id === r.id ? { ...item, enabled: !item.enabled } : item,
                              ),
                            }))
                          }
                        />
                      </div>
                    </div>
                  </div>
                ))}
              </section>
            )}

            {/* ==================================================
                VIEW 4: UNIFIED SETTINGS (⌘,)
                ================================================== */}
            {view === 'settings' && state && (
              <SettingsView
                tab={settingsTab}
                onTabChange={setSettingsTab}
                state={state}
                persist={persist}
                workspace={workspace}
                backlot={backlot}
                piConfig={piConfig}
                onRefreshAll={() => refreshAll()}
                showToast={showToast}
              />
            )}
          </div>
        </div>

        {/* Floating Command Bar (hidden on Settings so Settings feels calm & uncluttered) */}
        {view !== 'settings' && (
          <form className="floating-command" onSubmit={handleCommandSubmit}>
            <button
              type="button"
              className="mode-chip"
              onClick={() =>
                setCmdMode((m) => (m === 'code' ? 'review' : m === 'review' ? 'ask' : 'code'))
              }
            >
              {modeLabel}
            </button>
            <input
              ref={cmdRef}
              value={cmdInput}
              onChange={(e) => setCmdInput(e.target.value)}
              placeholder={
                view === 'sessions' && selectedRun
                  ? `Send follow-up to "${selectedRun.title.slice(0, 36)}"…`
                  : `Ask pi (${cmdMode}) in ${workspace?.name ?? 'workspace'}…`
              }
            />
            <button type="submit" className="btn-calm primary sm">
              Run
            </button>
          </form>
        )}
      </main>

      <div className={`toast ${toast ? 'show' : ''}`}>{toast ?? ''}</div>
    </div>
  );
}
