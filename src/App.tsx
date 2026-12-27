import React, { useCallback, useEffect, useRef, useState } from 'react';
import {
  Bot,
  Check,
  FolderOpen,
  GitBranch,
  GitPullRequest,
  MessageSquare,
  Play,
  Plus,
  RefreshCw,
  Shield,
  Square,
  Sun,
  Terminal,
} from 'lucide-react';
import {
  createGithubPr,
  fetchBacklotSnapshot,
  getHarnessStatus,
  inspectWorkspace,
  loadAppState,
  onHarnessEvent,
  pickWorkspaceFolder,
  postBacklotSlack,
  saveAgentsMd,
  saveAppState,
  sendHarnessFollowup,
  startHarnessRun,
  stopAllHarnessRuns,
  stopHarnessRun,
  type BacklotSnapshot,
  type HarnessStatus,
  type PersistedRun,
  type TotaState,
  type WorkspaceSnapshot,
} from './lib/bridge';

type ViewId = 'today' | 'sessions' | 'routines' | 'memory' | 'settings';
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
  const [harness, setHarness] = useState<HarnessStatus>({
    name: 'pi',
    available: false,
    cwd: '.',
  });
  const [state, setState] = useState<TotaState | null>(null);
  const [workspace, setWorkspace] = useState<WorkspaceSnapshot | null>(null);
  const [backlot, setBacklot] = useState<BacklotSnapshot | null>(null);
  const [backlotUrl, setBacklotUrl] = useState('http://127.0.0.1:8000');
  const [backlotToken, setBacklotToken] = useState('admin-service-token');
  const [piProvider, setPiProvider] = useState('');
  const [piModel, setPiModel] = useState('');
  const [refreshing, setRefreshing] = useState(false);

  // Active session selection
  const [selectedRunId, setSelectedRunId] = useState<string | null>(null);
  const [fleetPaused, setFleetPaused] = useState(false);

  // Command bar
  const [cmdMode, setCmdMode] = useState<CommandMode>('code');
  const [cmdInput, setCmdInput] = useState('');
  const cmdRef = useRef<HTMLInputElement>(null);

  // Real PR creation drawer inside Sessions / Today
  const [showPrForm, setShowPrForm] = useState(false);
  const [prTitle, setPrTitle] = useState('');
  const [prBody, setPrBody] = useState('');
  const [prDraft, setPrDraft] = useState(true);
  const [prSubmitting, setPrSubmitting] = useState(false);

  // Memory & AGENTS.md editor
  const [agentsDraft, setAgentsDraft] = useState('');
  const [newRuleText, setNewRuleText] = useState('');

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

  const refreshWorkspace = useCallback(async (cwd: string) => {
    setRefreshing(true);
    try {
      const [snap, bl] = await Promise.all([
        inspectWorkspace(cwd),
        fetchBacklotSnapshot(backlotUrl, backlotToken),
      ]);
      setWorkspace(snap);
      setBacklot(bl);
      setAgentsDraft(snap.agentsMd);
    } finally {
      setRefreshing(false);
    }
  }, [backlotToken, backlotUrl]);

  // Initial boot: load real state, probe pi, inspect active git repo
  useEffect(() => {
    let mounted = true;
    (async () => {
      const [h, loaded] = await Promise.all([getHarnessStatus(), loadAppState()]);
      if (!mounted) return;
      setHarness(h);
      const cwd = loaded.activeWorkspace && loaded.activeWorkspace !== '.' ? loaded.activeWorkspace : h.cwd;
      const normalized: TotaState = {
        ...loaded,
        activeWorkspace: cwd,
        recentWorkspaces: loaded.recentWorkspaces.includes(cwd)
          ? loaded.recentWorkspaces
          : [cwd, ...loaded.recentWorkspaces].slice(0, 6),
      };
      setState(normalized);
      if (normalized.runs.length > 0) {
        setSelectedRunId(normalized.runs[0].id);
      }
      await refreshWorkspace(cwd);
    })();

    return () => {
      mounted = false;
    };
  }, [refreshWorkspace]);

  // Listen to real `pi --mode rpc` events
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
            void refreshWorkspace(run.workspace);
            return { ...run, status: run.status === 'error' ? 'error' : 'done' };
          }

          if (ev.type === 'stopped') {
            void refreshWorkspace(run.workspace);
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
      }
    };
    window.addEventListener('keydown', onKeyDown);

    return () => {
      unlisten?.();
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [persist, refreshWorkspace]);

  const handlePickFolder = async () => {
    const picked = await pickWorkspaceFolder();
    if (!picked) return;
    persist((prev) => ({
      ...prev,
      activeWorkspace: picked,
      recentWorkspaces: [picked, ...prev.recentWorkspaces.filter((p) => p !== picked)].slice(0, 6),
    }));
    await refreshWorkspace(picked);
    showToast(`Switched workspace to ${picked}`);
  };

  const launchPiTask = async (prompt: string, mode: CommandMode, title?: string) => {
    if (!state) return;
    if (fleetPaused) {
      showToast('Agents are paused — click Resume first');
      return;
    }

    const cwd = state.activeWorkspace;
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
                    text: 'pi CLI not found in PATH. Install @mariozechner/pi-coding-agent and restart Tota.',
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
        provider: piProvider.trim() || undefined,
        model: piModel.trim() || undefined,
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

    // If viewing an active running/done session in Sessions view, send as follow-up!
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
        // Session process exited; start a fresh pi process carrying the follow-up
        await startHarnessRun({
          runId: currentRun.id,
          prompt: text,
          cwd: currentRun.workspace,
          mode: currentRun.mode,
          provider: piProvider.trim() || undefined,
          model: piModel.trim() || undefined,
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
      await refreshWorkspace(workspace.path);
      showToast(`Created PR: ${url}`);
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    } finally {
      setPrSubmitting(false);
    }
  };

  const handleSaveAgentsMd = async () => {
    if (!workspace) return;
    try {
      await saveAgentsMd(workspace.path, agentsDraft);
      await refreshWorkspace(workspace.path);
      showToast(`Saved ${workspace.name}/AGENTS.md`);
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleAddMemoryRule = (e: React.FormEvent) => {
    e.preventDefault();
    const rule = newRuleText.trim();
    if (!rule) return;
    persist((prev) => ({
      ...prev,
      memory: [
        {
          id: `mem-${Date.now()}`,
          rule,
          scope: workspace?.name ?? 'Global',
          createdAt: Date.now(),
        },
        ...prev.memory,
      ],
    }));
    setNewRuleText('');
    showToast('Saved rule to ~/.tota/state.json');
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

      {/* Warm Arc-style Sidebar */}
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
          <span className={`harness-chip ${harness.available ? 'live' : ''}`}>
            {harness.available ? `pi ${harness.version ?? ''}`.trim() : 'pi missing'}
          </span>
        </div>

        {/* Real Local Workspace Picker */}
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

          <button
            className={`nav-item ${view === 'memory' ? 'active' : ''}`}
            onClick={() => setView('memory')}
          >
            <span className="nav-item-left">
              <Bot size={16} strokeWidth={1.9} color="#7C5CFC" />
              Memory &amp; Rules
            </span>
            <span className="nav-count">{state?.memory.length ?? 0}</span>
          </button>

          <button
            className={`nav-item ${view === 'settings' ? 'active' : ''}`}
            onClick={() => setView('settings')}
          >
            <span className="nav-item-left">
              <Shield size={16} strokeWidth={1.9} color="var(--ink-2)" />
              Tools &amp; Trust
            </span>
          </button>
        </nav>

        <div className="sidebar-divider" />

        <div className="nav-section">
          <div className="space-label">Detected tools</div>
          <div className="tool-row" onClick={() => setView('settings')}>
            <span>pi harness</span>
            <span className={harness.available ? 'dot-live' : 'dot-off'} />
          </div>
          <div className="tool-row" onClick={() => setView('settings')}>
            <span>GitHub CLI (gh)</span>
            <span className={workspace?.ghAvailable ? 'dot-live' : 'dot-off'} />
          </div>
          <div className="tool-row" onClick={() => setView('settings')}>
            <span>Slack (Backlot)</span>
            <span className={backlot?.connected ? 'dot-live' : 'dot-off'} />
          </div>
          <div className="tool-row" onClick={() => setView('settings')}>
            <span>Linear (Backlot)</span>
            <span className={backlot?.connected ? 'dot-live' : 'dot-off'} />
          </div>
        </div>

        <div className="sidebar-bottom">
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
                VIEW 1: TODAY (100% Real Workspace + Live Runs + Open PRs)
                ================================================== */}
            {view === 'today' && (
              <section>
                <div className="page-head">
                  <div>
                    <h1 className="page-h1">Today</h1>
                    <p className="page-sub">
                      {workspace
                        ? `${workspace.name} (${workspace.branch ?? 'no git'}) · ${workspace.changes.length} local change${workspace.changes.length === 1 ? '' : 's'} · ${workspace.openPrs.length} open PR${workspace.openPrs.length === 1 ? '' : 's'}`
                        : 'Inspecting workspace…'}
                    </p>
                  </div>
                  <div style={{ display: 'flex', gap: 8 }}>
                    <button
                      className="btn-calm"
                      disabled={refreshing || !workspace}
                      onClick={() => workspace && void refreshWorkspace(workspace.path)}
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

                {/* Real GitHub PR Creation Sheet */}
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
                        placeholder="Summary of changes and test verification..."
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

                {/* Real Local Git Changes & Diff */}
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
                    Working tree is clean. Ask Tota below (<span className="mono">⌘K</span>) to implement a
                    change or review code in <span className="mono">{workspace?.name}</span>.
                  </div>
                )}

                {/* Real Open GitHub PRs via `gh pr list` */}
                <div className="section-title">
                  <span>Open GitHub Pull Requests ({workspace?.openPrs.length ?? 0})</span>
                  <span>{workspace?.ghAvailable ? 'Connected via gh CLI' : 'Run gh auth login to sync'}</span>
                </div>

                {workspace && workspace.openPrs.length > 0 ? (
                  <div className="task-list">
                    {workspace.openPrs.map((pr) => (
                      <div className="calm-card" key={pr.number}>
                        <div className="calm-card-row">
                          <div>
                            <div style={{ fontWeight: 600, fontSize: 14 }}>
                              #{pr.number} · {pr.title}
                            </div>
                            <div style={{ fontSize: 12.5, color: 'var(--ink-2)', marginTop: 2 }}>
                              Branch <span className="mono">{pr.headRefName}</span> · by {pr.author}
                            </div>
                          </div>
                          <button
                            className="btn-calm primary sm"
                            onClick={() =>
                              void launchPiTask(
                                `Run \`gh pr diff ${pr.number}\` and perform a thorough code review of PR #${pr.number} ("${pr.title}"). Highlight bugs, security risks, and missing tests with file paths and line numbers.`,
                                'review',
                                `Review PR #${pr.number} · ${pr.title}`,
                              )
                            }
                          >
                            Review with pi
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="calm-card" style={{ color: 'var(--ink-2)', fontSize: 13 }}>
                    {workspace?.ghAvailable
                      ? 'No open pull requests in this repository.'
                      : 'Sign in with GitHub CLI (`gh auth login`) to see and review real pull requests here.'}
                  </div>
                )}

                {/* Live Backlot Linear Issues & Slack Messages */}
                <div className="section-title">
                  <span>Linear issues ({backlot?.issues.length ?? 0})</span>
                  <span>
                    {backlot?.connected
                      ? `Backlot · ${backlot.linearCount} total`
                      : 'Start docker compose up -d to connect Backlot'}
                  </span>
                </div>

                {backlot?.connected && backlot.issues.length > 0 ? (
                  <div className="task-list" style={{ marginBottom: 18 }}>
                    {backlot.issues.slice(0, 6).map((issue) => (
                      <div className="calm-card" key={issue.id}>
                        <div className="calm-card-row">
                          <div style={{ minWidth: 0 }}>
                            <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                              <span className="soft-tag mono">{issue.identifier}</span>
                              <strong style={{ fontSize: 14 }}>{issue.title}</strong>
                              <span className="soft-tag">{issue.state}</span>
                            </div>
                            {issue.description && (
                              <div style={{ fontSize: 12.5, color: 'var(--ink-2)', marginTop: 4 }}>
                                {issue.description}
                              </div>
                            )}
                          </div>
                          <div style={{ display: 'flex', gap: 6, flexShrink: 0 }}>
                            <button
                              className="btn-calm sm"
                              onClick={async () => {
                                const ch = backlot.channels[0];
                                if (!ch) {
                                  showToast('No Slack channel available in Backlot');
                                  return;
                                }
                                try {
                                  await postBacklotSlack(
                                    ch.id,
                                    `[Tota] Picked up Linear ${issue.identifier}: ${issue.title}`,
                                    undefined,
                                    backlotUrl,
                                    backlotToken,
                                  );
                                  showToast(`Posted ${issue.identifier} update to Slack #${ch.name}`);
                                  if (workspace) await refreshWorkspace(workspace.path);
                                } catch (err) {
                                  showToast(err instanceof Error ? err.message : String(err));
                                }
                              }}
                            >
                              Post to Slack
                            </button>
                            <button
                              className="btn-calm primary sm"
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
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="calm-card" style={{ color: 'var(--ink-2)', fontSize: 13, marginBottom: 18 }}>
                    {backlot?.connected
                      ? 'No Linear issues found in Backlot.'
                      : 'Run `docker compose up -d` to stream emulated Linear issues from Backlot.'}
                  </div>
                )}

                <div className="section-title">
                  <span>Slack messages ({backlot?.messages.length ?? 0})</span>
                  <span>
                    {backlot?.connected
                      ? `Backlot · ${backlot.channels.length} channels`
                      : 'Offline'}
                  </span>
                </div>

                {backlot?.connected && backlot.messages.length > 0 ? (
                  <div className="task-list" style={{ marginBottom: 18 }}>
                    {backlot.messages.slice(0, 6).map((m) => (
                      <div className="calm-card" key={`${m.channelId}-${m.ts}`}>
                        <div className="calm-card-row">
                          <div style={{ minWidth: 0 }}>
                            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                              <span className="soft-tag mono">#{m.channelName}</span>
                              <span className="mono" style={{ fontSize: 11.5, color: 'var(--ink-3)' }}>
                                {m.user}
                              </span>
                            </div>
                            <div style={{ fontSize: 13.5, color: 'var(--ink)', marginTop: 5 }}>
                              {m.text}
                            </div>
                          </div>
                          <div style={{ display: 'flex', gap: 6, flexShrink: 0 }}>
                            <button
                              className="btn-calm sm"
                              onClick={async () => {
                                try {
                                  await postBacklotSlack(
                                    m.channelId,
                                    `Tota acknowledged: picking this up now.`,
                                    m.ts,
                                    backlotUrl,
                                    backlotToken,
                                  );
                                  showToast(`Replied in #${m.channelName}`);
                                  if (workspace) await refreshWorkspace(workspace.path);
                                } catch (err) {
                                  showToast(err instanceof Error ? err.message : String(err));
                                }
                              }}
                            >
                              Reply
                            </button>
                            <button
                              className="btn-calm primary sm"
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
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="calm-card" style={{ color: 'var(--ink-2)', fontSize: 13, marginBottom: 18 }}>
                    {backlot?.connected
                      ? 'No Slack messages found.'
                      : 'Run `docker compose up -d` to stream emulated Slack channels from Backlot.'}
                  </div>
                )}

                {backlot?.connected && backlot.pullRequests.length > 0 && (
                  <>
                    <div className="section-title">
                      <span>Backlot GitHub PRs ({backlot.pullRequests.length})</span>
                    </div>
                    <div className="task-list" style={{ marginBottom: 18 }}>
                      {backlot.pullRequests.map((pr) => (
                        <div className="calm-card" key={`${pr.repo}-${pr.number}`}>
                          <div className="calm-card-row">
                            <div>
                              <strong style={{ fontSize: 14 }}>
                                {pr.repo} #{pr.number} · {pr.title}
                              </strong>
                              <div style={{ fontSize: 12, color: 'var(--ink-3)', marginTop: 2 }}>
                                State: {pr.state}
                              </div>
                            </div>
                            <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
                              <span className="soft-tag sage">{pr.state}</span>
                              <button
                                className="btn-calm sm"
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
                        </div>
                      ))}
                    </div>
                  </>
                )}

                {/* Real Recent Pi Sessions */}
                <div className="section-title">
                  <span>Recent pi sessions ({runs.length})</span>
                </div>
                {runs.length > 0 ? (
                  <div className="task-list">
                    {runs.slice(0, 6).map((r) => (
                      <article
                        key={r.id}
                        className="task-item"
                        onClick={() => {
                          setSelectedRunId(r.id);
                          setView('sessions');
                        }}
                      >
                        <button className="task-summary">
                          <span
                            className={`ring-icon ${
                              r.status === 'running'
                                ? 'running'
                                : r.status === 'done'
                                  ? 'done'
                                  : 'attention'
                            }`}
                          >
                            {r.status === 'done' && <Check size={11} strokeWidth={3} />}
                          </span>
                          <div>
                            <div className="task-title">{r.title}</div>
                            <div className="task-meta">
                              <span className="soft-tag">{r.mode}</span>
                              <span>{r.messages.length} events</span>
                              {r.shaAtRun && <span className="mono">{r.shaAtRun}</span>}
                            </div>
                          </div>
                          <span className="mono" style={{ color: 'var(--ink-3)' }}>
                            {formatTimeAgo(r.createdAt)}
                          </span>
                        </button>
                      </article>
                    ))}
                  </div>
                ) : (
                  <div className="empty-state">
                    <div style={{ fontWeight: 600, color: 'var(--ink)', marginBottom: 4 }}>
                      No sessions yet
                    </div>
                    <div style={{ fontSize: 13 }}>
                      Press <span className="mono">⌘K</span> or use the bar below to launch your first real{' '}
                      <span className="mono">pi</span> coding or review task.
                    </div>
                  </div>
                )}
              </section>
            )}

            {/* ==================================================
                VIEW 2: SESSIONS (Live pi --mode rpc Stream)
                ================================================== */}
            {view === 'sessions' && (
              <section>
                <div className="page-head">
                  <div>
                    <h1 className="page-h1">{selectedRun ? selectedRun.title : 'Sessions'}</h1>
                    <p className="page-sub">
                      {selectedRun
                        ? `${selectedRun.mode.toUpperCase()} · ${selectedRun.workspace} · ${selectedRun.status}`
                        : `Start a live pi --mode rpc session in ${workspace?.name ?? 'your workspace'}.`}
                    </p>
                  </div>
                  <div style={{ display: 'flex', gap: 8 }}>
                    {selectedRun?.status === 'running' && (
                      <button className="btn-calm" onClick={() => void handleStopRun(selectedRun.id)}>
                        <Square size={12} />
                        Stop
                      </button>
                    )}
                    <button
                      className="btn-calm"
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
                        </div>
                      ),
                    )}

                    {selectedRun.status === 'running' && (
                      <div className="tool-call-line">
                        <span className="ring-icon running" style={{ width: 13, height: 13 }} />
                        <span>pi is working in {selectedRun.workspace}…</span>
                      </div>
                    )}

                    {workspace && workspace.changes.length > 0 && (
                      <div style={{ marginTop: 20 }}>
                        <div className="section-title">
                          <span>Live workspace diff ({workspace.changes.length} files)</span>
                          {workspace.ghAvailable && (
                            <button
                              className="btn-calm sm primary"
                              onClick={() => {
                                setView('today');
                                setShowPrForm(true);
                              }}
                            >
                              Create PR from diff
                            </button>
                          )}
                        </div>
                        <div className="code-sheet">
                          <div className="diff-scroll">{renderDiffLines(workspace.diff)}</div>
                        </div>
                      </div>
                    )}
                  </div>
                ) : (
                  <div className="empty-state">
                    <div style={{ fontWeight: 600, color: 'var(--ink)', marginBottom: 6 }}>
                      Ready for a live pi session
                    </div>
                    <div style={{ fontSize: 13, marginBottom: 14 }}>
                      Type a coding, PR review, or investigation prompt in the bar below to spawn{' '}
                      <span className="mono">pi --mode rpc</span> in <span className="mono">{workspace?.name}</span>.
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
                      <button
                        className="btn-calm"
                        onClick={() =>
                          void launchPiTask(
                            'Check git status and recent commits, and suggest the next high-value improvement.',
                            'ask',
                            'Audit recent commits',
                          )
                        }
                      >
                        Audit recent commits
                      </button>
                    </div>
                  </div>
                )}
              </section>
            )}

            {/* ==================================================
                VIEW 3: ROUTINES (Persisted + Executable Now!)
                ================================================== */}
            {view === 'routines' && (
              <section>
                <div className="page-head">
                  <div>
                    <h1 className="page-h1">Routines</h1>
                    <p className="page-sub">
                      Reusable autonomous instructions saved in <span className="mono">~/.tota/state.json</span>.
                      Run any routine on demand with <span className="mono">pi</span>.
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
                          placeholder="Routine title (e.g. Pre-PR security & test check)"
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
                        placeholder="Instruction for pi when this routine runs..."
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
                VIEW 4: MEMORY & REAL AGENTS.md EDITOR
                ================================================== */}
            {view === 'memory' && (
              <section>
                <div className="page-head">
                  <div>
                    <h1 className="page-h1">Memory &amp; Rules</h1>
                    <p className="page-sub">
                      Rules here are injected into every <span className="mono">pi</span> run, and you can
                      edit your repo’s actual <span className="mono">AGENTS.md</span> directly.
                    </p>
                  </div>
                </div>

                <div className="section-title">
                  <span>Team memory rules (injected into pi prompts)</span>
                </div>

                <form
                  onSubmit={handleAddMemoryRule}
                  style={{ display: 'flex', gap: 8, marginBottom: 14 }}
                >
                  <input
                    className="field-input"
                    value={newRuleText}
                    onChange={(e) => setNewRuleText(e.target.value)}
                    placeholder="Add a rule (e.g. Always run bun run build before finishing)..."
                  />
                  <button type="submit" className="btn-calm primary">
                    Add rule
                  </button>
                </form>

                <div className="calm-card" style={{ marginBottom: 24 }}>
                  {state && state.memory.length > 0 ? (
                    state.memory.map((item) => (
                      <div className="memory-item" key={item.id}>
                        <div>
                          <div style={{ fontWeight: 550, fontSize: 13.5 }}>{item.rule}</div>
                          <div style={{ fontSize: 12, color: 'var(--ink-3)', marginTop: 2 }}>
                            Scope: {item.scope} · {formatTimeAgo(item.createdAt)}
                          </div>
                        </div>
                        <button
                          className="btn-calm sm"
                          onClick={() =>
                            persist((prev) => ({
                              ...prev,
                              memory: prev.memory.filter((m) => m.id !== item.id),
                            }))
                          }
                        >
                          Remove
                        </button>
                      </div>
                    ))
                  ) : (
                    <div style={{ fontSize: 13, color: 'var(--ink-2)' }}>
                      No custom memory rules saved yet.
                    </div>
                  )}
                </div>

                <div className="section-title">
                  <span>Repository AGENTS.md ({workspace?.name}/AGENTS.md)</span>
                  <button className="btn-calm sm primary" onClick={handleSaveAgentsMd}>
                    Save AGENTS.md
                  </button>
                </div>
                <textarea
                  className="field-textarea"
                  value={agentsDraft}
                  onChange={(e) => setAgentsDraft(e.target.value)}
                  placeholder="# Project instructions for pi and autonomous agents..."
                />
              </section>
            )}

            {/* ==================================================
                VIEW 5: TOOLS & TRUST (Real local status + saved config)
                ================================================== */}
            {view === 'settings' && state && (
              <section>
                <div className="page-head">
                  <div>
                    <h1 className="page-h1">Tools &amp; Trust</h1>
                    <p className="page-sub">
                      Live status of local tools and persisted settings stored in{' '}
                      <span className="mono">~/.tota/state.json</span>.
                    </p>
                  </div>
                </div>

                <div className="tool-grid">
                  <div className="tool-card">
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                      <strong>pi Harness</strong>
                      <span className={harness.available ? 'dot-live' : 'dot-off'} />
                    </div>
                    <div className="mono" style={{ fontSize: 11.5, color: 'var(--ink-2)', marginTop: 6 }}>
                      {harness.available ? `${harness.binaryPath} (${harness.version})` : 'Not found in PATH'}
                    </div>
                  </div>
                  <div className="tool-card">
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                      <strong>GitHub CLI (gh)</strong>
                      <span className={workspace?.ghAvailable ? 'dot-live' : 'dot-off'} />
                    </div>
                    <div style={{ fontSize: 12, color: 'var(--ink-2)', marginTop: 6 }}>
                      {workspace?.ghAvailable
                        ? `Authenticated · ${workspace.openPrs.length} open PRs`
                        : 'Run `gh auth login` in terminal'}
                    </div>
                  </div>
                  <div className="tool-card">
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                      <strong>Git Workspace</strong>
                      <span className={workspace?.isGit ? 'dot-live' : 'dot-off'} />
                    </div>
                    <div className="mono" style={{ fontSize: 11.5, color: 'var(--ink-2)', marginTop: 6 }}>
                      {workspace?.remoteUrl ?? workspace?.path ?? 'None'}
                    </div>
                  </div>
                </div>

                <div className="section-title">
                  <span>pi Harness model override (optional)</span>
                </div>
                <div className="calm-card" style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10, marginBottom: 18 }}>
                  <div>
                    <div style={{ fontSize: 12, fontWeight: 550, marginBottom: 4 }}>Provider (e.g. anthropic, openai, google)</div>
                    <input
                      className="field-input mono"
                      value={piProvider}
                      onChange={(e) => setPiProvider(e.target.value)}
                      placeholder="Leave blank for pi default"
                    />
                  </div>
                  <div>
                    <div style={{ fontSize: 12, fontWeight: 550, marginBottom: 4 }}>Model (e.g. claude-sonnet-4-5, gpt-4o)</div>
                    <input
                      className="field-input mono"
                      value={piModel}
                      onChange={(e) => setPiModel(e.target.value)}
                      placeholder="Leave blank for pi default"
                    />
                  </div>
                </div>

                <div className="section-title">
                  <span>Backlot local emulator (Slack · Linear · GitHub)</span>
                  <button
                    className="btn-calm sm primary"
                    onClick={() => workspace && void refreshWorkspace(workspace.path)}
                  >
                    Sync Backlot
                  </button>
                </div>
                <div className="calm-card" style={{ display: 'flex', flexDirection: 'column', gap: 12, marginBottom: 18 }}>
                  <div className="step-row" style={{ paddingTop: 0 }}>
                    <span>Status</span>
                    <span className={`soft-tag ${backlot?.connected ? 'sage' : 'coral'}`}>
                      {backlot?.connected
                        ? `Connected · ${backlot.slackCount} Slack · ${backlot.linearCount} Linear · ${backlot.githubCount} GitHub`
                        : 'Disconnected (run docker compose up -d)'}
                    </span>
                  </div>
                  <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
                    <div>
                      <div style={{ fontSize: 12, fontWeight: 550, marginBottom: 4 }}>Backlot URL</div>
                      <input
                        className="field-input mono"
                        value={backlotUrl}
                        onChange={(e) => setBacklotUrl(e.target.value)}
                      />
                    </div>
                    <div>
                      <div style={{ fontSize: 12, fontWeight: 550, marginBottom: 4 }}>API Token</div>
                      <input
                        className="field-input mono"
                        value={backlotToken}
                        onChange={(e) => setBacklotToken(e.target.value)}
                      />
                    </div>
                  </div>
                </div>

                <div className="section-title">
                  <span>Integrations &amp; guardrails</span>
                </div>
                <div className="calm-card" style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
                  <div>
                    <div style={{ fontSize: 12.5, fontWeight: 550, marginBottom: 4 }}>
                      Slack Webhook / Channel (for future listener)
                    </div>
                    <input
                      className="field-input"
                      value={state.slackWebhook}
                      onChange={(e) => persist((p) => ({ ...p, slackWebhook: e.target.value }))}
                      placeholder="#eng-incidents or https://hooks.slack.com/..."
                    />
                  </div>
                  <div>
                    <div style={{ fontSize: 12.5, fontWeight: 550, marginBottom: 4 }}>
                      Linear Team Key
                    </div>
                    <input
                      className="field-input"
                      value={state.linearTeam}
                      onChange={(e) => persist((p) => ({ ...p, linearTeam: e.target.value }))}
                      placeholder="e.g. ENG or LIN"
                    />
                  </div>
                  <div className="step-row">
                    <div>
                      <strong>Plan gate on sensitive paths</strong>
                      <div style={{ fontSize: 12, color: 'var(--ink-3)' }}>
                        Require confirmation before editing auth or migration files
                      </div>
                    </div>
                    <button
                      className={`toggle-pill ${state.planGateSensitive ? '' : 'off'}`}
                      onClick={() =>
                        persist((p) => ({ ...p, planGateSensitive: !p.planGateSensitive }))
                      }
                    />
                  </div>
                </div>
              </section>
            )}
          </div>
        </div>

        {/* Always-Ready Floating Command Pill */}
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
      </main>

      <div className={`toast ${toast ? 'show' : ''}`}>{toast ?? ''}</div>
    </div>
  );
}
