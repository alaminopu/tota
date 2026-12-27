import React, { useEffect, useRef, useState } from 'react';
import {
  Activity,
  Bot,
  Check,
  MessageSquare,
  Plus,
  RefreshCw,
  Shield,
  Sun,
} from 'lucide-react';
import {
  getHarnessStatus,
  onHarnessEvent,
  sendHarnessFollowup,
  startHarnessRun,
  stopAllHarnessRuns,
  type HarnessStatus,
} from './lib/bridge';

type ViewId = 'today' | 'chat' | 'routines' | 'agents' | 'outcomes' | 'trust';
type DetailTab = 'diff' | 'notes' | 'effects' | 'postpr';
type CommandMode = 'code' | 'review' | 'ask';

interface MemoryRule {
  id: string;
  rule: string;
  meta: string;
  tag: string;
  tone: 'default' | 'sage' | 'amber' | 'blue';
}

interface ChatMessage {
  id: string;
  role: 'me' | 'tota';
  text: string;
  meta?: string;
  streaming?: boolean;
}

const INITIAL_MEMORY: MemoryRule[] = [
  {
    id: 'm1',
    rule: 'Always run pnpm test:auth before opening any PR on acme/core-api.',
    meta: 'Learned from PR #1018 · Jordan D. · Used 14 times',
    tag: 'Repo scope',
    tone: 'default',
  },
  {
    id: 'm2',
    rule: 'Prefix PR titles with [LIN-XXX] and include the Slack thread link in the description.',
    meta: 'Pinned team rule · Org scope',
    tag: 'Pinned',
    tone: 'sage',
  },
  {
    id: 'm3',
    rule: 'Never modify database migrations without pausing for a Plan Gate first.',
    meta: 'Learned from rejected PR #994 · Expires never',
    tag: 'Safety',
    tone: 'amber',
  },
];

export default function App() {
  const [view, setView] = useState<ViewId>('today');
  const [harness, setHarness] = useState<HarnessStatus>({
    name: 'pi',
    available: false,
    cwd: '/Users/alamin/Server/Projects/tota',
  });

  // Today view state
  const [expanded, setExpanded] = useState<Record<string, boolean>>({
    oauth: true,
    plan: false,
    stripe: false,
  });
  const [detailTab, setDetailTab] = useState<DetailTab>('diff');
  const [oauthSha, setOauthSha] = useState('8f3a2c');
  const [oauthStale, setOauthStale] = useState(false);
  const [oauthApproved, setOauthApproved] = useState(false);
  const [takeoverOn, setTakeoverOn] = useState(false);
  const [oauthReply, setOauthReply] = useState('');
  const [planApproved, setPlanApproved] = useState(false);
  const [stripeResolved, setStripeResolved] = useState(false);

  // Fleet & safety state
  const [fleetPaused, setFleetPaused] = useState(false);
  const [routinesOn, setRoutinesOn] = useState([true, true, true]);
  const [memory, setMemory] = useState<MemoryRule[]>(INITIAL_MEMORY);

  // Code & Review live pi chat state
  const [cmdMode, setCmdMode] = useState<CommandMode>('code');
  const [cmdInput, setCmdInput] = useState('');
  const [activeRunId, setActiveRunId] = useState<string | null>(null);
  const [stagedCount, setStagedCount] = useState(2);
  const [critStaged, setCritStaged] = useState(true);
  const [liveMessages, setLiveMessages] = useState<ChatMessage[]>([]);

  // Toast
  const [toast, setToast] = useState<string | null>(null);
  const toastTimer = useRef<number | null>(null);
  const cmdRef = useRef<HTMLInputElement>(null);

  const needsCount =
    (oauthApproved ? 0 : 1) + (planApproved ? 0 : 1) + (stripeResolved ? 0 : 1);

  const showToast = (msg: string) => {
    setToast(msg);
    if (toastTimer.current) window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), 2600);
  };

  useEffect(() => {
    void getHarnessStatus().then(setHarness);

    let unlisten: (() => void) | undefined;
    void onHarnessEvent((ev) => {
      if (ev.type === 'text_delta' && ev.text) {
        setLiveMessages((prev) => {
          const idx = prev.findIndex((m) => m.id === ev.runId && m.role === 'tota');
          if (idx === -1) {
            return [
              ...prev,
              {
                id: ev.runId,
                role: 'tota',
                text: ev.text ?? '',
                meta: 'pi --mode rpc · streaming',
                streaming: true,
              },
            ];
          }
          const next = [...prev];
          next[idx] = { ...next[idx], text: next[idx].text + ev.text, streaming: true };
          return next;
        });
      } else if (ev.type === 'tool_start') {
        setLiveMessages((prev) => [
          ...prev,
          {
            id: `${ev.runId}-tool-${ev.timestamp}`,
            role: 'tota',
            text: `Running tool: ${ev.toolName ?? 'tool'}...`,
            meta: 'pi tool call',
          },
        ]);
      } else if (ev.type === 'turn_end' || ev.type === 'stopped') {
        setLiveMessages((prev) =>
          prev.map((m) =>
            m.id === ev.runId
              ? { ...m, streaming: false, meta: 'pi --mode rpc · ready' }
              : m,
          ),
        );
      } else if (ev.type === 'error' && ev.text) {
        setLiveMessages((prev) => [
          ...prev,
          {
            id: `${ev.runId}-err-${ev.timestamp}`,
            role: 'tota',
            text: `pi error: ${ev.text}`,
            meta: 'Harness status',
          },
        ]);
      }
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
  }, []);

  const toggleExpand = (key: string) =>
    setExpanded((prev) => ({ ...prev, [key]: !prev[key] }));

  const invalidateApproval = (newSha: string, reason: string) => {
    setOauthSha(newSha);
    setOauthStale(true);
    showToast(reason);
  };

  const handleOauthTweak = (e: React.FormEvent) => {
    e.preventDefault();
    if (!oauthReply.trim()) return;
    invalidateApproval('b4c91e', 'Updated branch to b4c91e — prior 8f3a2c approval invalidated');
    setOauthReply('');
  };

  const handleRejectAndTeach = () => {
    setMemory((prev) => [
      {
        id: `m-${Date.now()}`,
        rule: 'Map lock timeout errors in src/auth/** to HTTP 503 before opening PRs.',
        meta: 'Learned from PR #1042 · Jordan D. · Just now',
        tag: 'New',
        tone: 'blue',
      },
      ...prev,
    ]);
    showToast('Saved correction to Triage-Agent memory');
  };

  const handlePauseAll = async () => {
    const next = !fleetPaused;
    setFleetPaused(next);
    if (next) {
      await stopAllHarnessRuns();
      setActiveRunId(null);
      showToast('Paused all agents and stopped active pi workers');
    } else {
      showToast('Resumed autonomous fleet');
    }
  };

  const cycleMode = () => {
    setCmdMode((m) => (m === 'code' ? 'review' : m === 'review' ? 'ask' : 'code'));
  };

  const handleGlobalCommand = async (e: React.FormEvent) => {
    e.preventDefault();
    const prompt = cmdInput.trim();
    if (!prompt) return;
    if (fleetPaused) {
      showToast('Fleet is paused — resume before starting a new task');
      return;
    }

    setCmdInput('');
    setView('chat');

    const msgId = `user-${Date.now()}`;
    setLiveMessages((prev) => [
      ...prev,
      { id: msgId, role: 'me', text: prompt, meta: `${cmdMode.toUpperCase()} · ${harness.cwd}` },
    ]);

    if (activeRunId && harness.available) {
      try {
        await sendHarnessFollowup(activeRunId, prompt);
        showToast('Sent follow-up to active pi session');
        return;
      } catch {
        // fall through to starting a new session
      }
    }

    const runId = `run-${Date.now()}`;
    setActiveRunId(runId);

    if (harness.available) {
      try {
        await startHarnessRun({
          runId,
          prompt,
          cwd: harness.cwd,
          mode: cmdMode,
        });
        showToast(`Started pi (${cmdMode}) in ${harness.cwd}`);
      } catch (err) {
        setLiveMessages((prev) => [
          ...prev,
          {
            id: `${runId}-err`,
            role: 'tota',
            text: `Could not launch pi: ${err instanceof Error ? err.message : String(err)}`,
            meta: 'Harness error',
          },
        ]);
      }
    } else {
      setLiveMessages((prev) => [
        ...prev,
        {
          id: runId,
          role: 'tota',
          text: `Queued "${prompt}" in preview mode. Launch via Tauri desktop with pi installed to execute live against your workspace.`,
          meta: 'Preview fallback',
        },
      ]);
      showToast('Started preview task');
    }
  };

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
            {harness.available ? `pi ${harness.version ?? ''}`.trim() : 'pi offline'}
          </span>
        </div>

        <button className="compose-pill" onClick={() => cmdRef.current?.focus()}>
          <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
            <Plus size={15} strokeWidth={2.2} color="var(--accent)" />
            New coding or review task
          </span>
          <span className="mono" style={{ color: 'var(--ink-3)', fontSize: 11 }}>
            ⌘K
          </span>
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
            <span className={`nav-count ${needsCount > 0 ? 'attention' : ''}`}>{needsCount}</span>
          </button>

          <button
            className={`nav-item ${view === 'chat' ? 'active' : ''}`}
            onClick={() => setView('chat')}
          >
            <span className="nav-item-left">
              <MessageSquare size={16} strokeWidth={1.9} color="var(--accent)" />
              Code &amp; Review
            </span>
            <span className="nav-count">{2 + liveMessages.filter((m) => m.role === 'me').length}</span>
          </button>

          <button
            className={`nav-item ${view === 'routines' ? 'active' : ''}`}
            onClick={() => setView('routines')}
          >
            <span className="nav-item-left">
              <RefreshCw size={16} strokeWidth={1.9} color="var(--sage)" />
              Routines
            </span>
            <span className="nav-count">3</span>
          </button>

          <button
            className={`nav-item ${view === 'agents' ? 'active' : ''}`}
            onClick={() => setView('agents')}
          >
            <span className="nav-item-left">
              <Bot size={16} strokeWidth={1.9} color="#7C5CFC" />
              Agents &amp; Memory
            </span>
            <span className="nav-count">{memory.length}</span>
          </button>

          <button
            className={`nav-item ${view === 'outcomes' ? 'active' : ''}`}
            onClick={() => setView('outcomes')}
          >
            <span className="nav-item-left">
              <Activity size={16} strokeWidth={1.9} color="var(--ink-2)" />
              Outcomes
            </span>
          </button>

          <button
            className={`nav-item ${view === 'trust' ? 'active' : ''}`}
            onClick={() => setView('trust')}
          >
            <span className="nav-item-left">
              <Shield size={16} strokeWidth={1.9} color="var(--ink-2)" />
              Trust &amp; Tools
            </span>
          </button>
        </nav>

        <div className="sidebar-divider" />

        <div className="nav-section">
          <div className="space-label">Connected</div>
          <div className="tool-row" onClick={() => setView('trust')}>
            <span>Slack · #eng-incidents</span>
            <span className="dot-live" />
          </div>
          <div className="tool-row" onClick={() => setView('trust')}>
            <span>Linear · Core Eng</span>
            <span className="dot-live" />
          </div>
          <div className="tool-row" onClick={() => setView('trust')}>
            <span>GitHub · acme/core-api</span>
            <span className="dot-live" />
          </div>
        </div>

        <div className="sidebar-bottom">
          <div className="fleet-pill">
            <span>{fleetPaused ? 'All agents paused' : 'Active · $18.40 / $100'}</span>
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
            <span>All autonomous agents are paused. Active pi workers were stopped cleanly.</span>
            <button className="btn-calm sm" onClick={handlePauseAll}>
              Resume fleet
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
                      {needsCount} items waiting on you, 2 running quietly in the background.
                    </p>
                  </div>
                  <button className="soft-tag sage" onClick={() => setView('outcomes')}>
                    88.4% PR merge rate · $0.58 avg
                  </button>
                </div>

                <div className="section-title">
                  <span>Needs you</span>
                  <span style={{ fontWeight: 400 }}>Click any item to expand</span>
                </div>

                <div className="task-list">
                  {/* OAuth PR Approval Sheet */}
                  <article className={`task-item ${expanded.oauth ? 'expanded' : ''}`}>
                    <button className="task-summary" onClick={() => toggleExpand('oauth')}>
                      <span className={`ring-icon ${oauthApproved ? 'done' : 'attention'}`}>
                        {oauthApproved && <Check size={11} strokeWidth={3} />}
                      </span>
                      <div>
                        <div className="task-title">Fix OAuth token refresh race for mobile</div>
                        <div className="task-meta">
                          <span>Slack #eng-incidents → Linear LIN-482</span>
                          <span className={`soft-tag ${oauthApproved ? 'sage' : 'amber'}`}>
                            {oauthApproved
                              ? 'PR #1042 opened · CI running'
                              : oauthStale
                                ? 'Updated · re-verify diff'
                                : 'Ready to open PR #1042'}
                          </span>
                          <span className="soft-tag">Sanitized · No network</span>
                        </div>
                      </div>
                      <span className="mono" style={{ color: 'var(--ink-3)' }}>
                        $0.42
                      </span>
                    </button>

                    {expanded.oauth && (
                      <div className="task-detail">
                        {takeoverOn && (
                          <div className="takeover-strip">
                            <span>
                              Local takeover active:{' '}
                              <span
                                className="mono"
                                style={{ background: '#fff', padding: '2px 6px', borderRadius: 5 }}
                              >
                                tota checkout run-1042
                              </span>
                            </span>
                            <button className="btn-calm sm primary" onClick={() => setTakeoverOn(false)}>
                              Hand back to Tota
                            </button>
                          </div>
                        )}

                        <p className="story-copy">
                          Two concurrent mobile requests were revoking each other’s rotating token in{' '}
                          <span className="mono">src/auth/refresh.ts</span>. Your plan was approved earlier,
                          the per-user lock is in place, and the new regression test failed before the patch
                          and passes now.
                        </p>

                        <div className="proof-strip">
                          <div className="proof-pill before">
                            <div style={{ fontWeight: 600 }}>Failed before fix</div>
                            <div className="mono" style={{ marginTop: 2 }}>
                              concurrent refresh → 401
                            </div>
                          </div>
                          <div className="proof-pill after">
                            <div style={{ fontWeight: 600 }}>Passes after fix</div>
                            <div className="mono" style={{ marginTop: 2 }}>
                              14 / 14 tests green · 1.4s
                            </div>
                          </div>
                        </div>

                        <div className="detail-tabs">
                          <button
                            className={`d-tab ${detailTab === 'diff' ? 'active' : ''}`}
                            onClick={() => setDetailTab('diff')}
                          >
                            Code diff (+14 -4)
                          </button>
                          <button
                            className={`d-tab ${detailTab === 'notes' ? 'active' : ''}`}
                            onClick={() => setDetailTab('notes')}
                          >
                            Evidence &amp; risk
                          </button>
                          <button
                            className={`d-tab ${detailTab === 'effects' ? 'active' : ''}`}
                            onClick={() => setDetailTab('effects')}
                          >
                            What changed (3)
                          </button>
                          <button
                            className={`d-tab ${detailTab === 'postpr' ? 'active' : ''}`}
                            onClick={() => setDetailTab('postpr')}
                          >
                            Post-PR
                          </button>
                        </div>

                        {detailTab === 'diff' && (
                          <div className="code-sheet">
                            <div className="code-sheet-head">
                              <span>src/auth/refresh.ts</span>
                              <span>commit {oauthSha} · acting as tota-bot</span>
                            </div>
                            <div className="c-line"> 16  export async function rotateSession(userId: string) {'{'}</div>
                            <div className="c-line del">-17    const next = await issueTokenPair(userId);</div>
                            <div className="c-line del">-18    await revokePrevious(userId);</div>
                            <div className="c-line add">+17    return withUserLock(userId, {'{'} timeoutMs: 3000 {'}'}, async () =&gt; {'{'}</div>
                            <div className="c-line add">+18      const cached = await getRecentRotation(userId);</div>
                            <div className="c-line add">+19      if (cached) return cached;</div>
                            <div className="c-line add">+20      const next = await issueTokenPair(userId);</div>
                            <div className="c-line add">+21      await revokePrevious(userId);</div>
                            <div className="c-line add">+22      return next;</div>
                            <div className="c-line add">+23    {'}'});</div>
                            <div className="c-inline-note">
                              <span>
                                <strong>Review note (line 17):</strong> Map 3000ms lock timeout to HTTP 503?
                              </span>
                              <button
                                className="btn-calm sm"
                                onClick={() =>
                                  invalidateApproval(
                                    'c72d10',
                                    'Applied 503 timeout mapping (c72d10) — approval reset for safety',
                                  )
                                }
                              >
                                Apply 503 fix
                              </button>
                            </div>
                            <div className="c-line"> 24  {'}'}</div>
                          </div>
                        )}

                        {detailTab === 'notes' && (
                          <div style={{ marginBottom: 14 }}>
                            <div className="step-row">
                              <span>Why paused</span>
                              <strong>
                                Rule <span className="mono">auth-path-guard</span> requires lead approval
                              </strong>
                            </div>
                            <div className="step-row">
                              <span>Blast radius</span>
                              <span>
                                2 files in <span className="mono">src/auth/**</span> · High risk
                              </span>
                            </div>
                            <div className="step-row">
                              <span>Assumption</span>
                              <span>In-memory mutex fits sticky sessions; Redis lock deferred</span>
                            </div>
                            <div className="step-row">
                              <span>Untested area</span>
                              <span>Staging mobile E2E skipped (no-egress sandbox)</span>
                            </div>
                          </div>
                        )}

                        {detailTab === 'effects' && (
                          <div style={{ marginBottom: 14 }}>
                            <div className="step-row">
                              <span>
                                GitHub branch <span className="mono">agent/lin-482-oauth</span>
                              </span>
                              <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                                <span className="soft-tag sage">Reversible</span>
                                <button
                                  className="btn-calm sm"
                                  onClick={() => showToast('Deleted remote branch agent/lin-482-oauth')}
                                >
                                  Undo
                                </button>
                              </div>
                            </div>
                            <div className="step-row">
                              <span>
                                Linear <span className="mono">LIN-482</span> moved to In Review
                              </span>
                              <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                                <span className="soft-tag sage">Reversible</span>
                                <button
                                  className="btn-calm sm"
                                  onClick={() => showToast('Moved LIN-482 back to In Progress')}
                                >
                                  Undo
                                </button>
                              </div>
                            </div>
                            <div className="step-row">
                              <span>
                                Slack reply posted in <span className="mono">#eng-incidents</span>
                              </span>
                              <div style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
                                <span className="soft-tag coral">Cannot undo</span>
                                <button
                                  className="btn-calm sm"
                                  onClick={() => showToast('Drafted correction reply in #eng-incidents')}
                                >
                                  Post correction
                                </button>
                              </div>
                            </div>
                          </div>
                        )}

                        {detailTab === 'postpr' && (
                          <div style={{ marginBottom: 14 }}>
                            <div className="step-row">
                              <span>1. Open Pull Request #1042</span>
                              <span className={`soft-tag ${oauthApproved ? 'sage' : 'amber'}`}>
                                {oauthApproved ? 'Opened' : 'Waiting on you'}
                              </span>
                            </div>
                            <div className="step-row">
                              <span>2. GitHub CI &amp; security checks</span>
                              <span className="soft-tag">Pending</span>
                            </div>
                            <div className="step-row">
                              <span>3. Human review &amp; merge</span>
                              <span className="soft-tag">Manual merge only</span>
                            </div>
                            <div className="step-row">
                              <span>4. Deploy &amp; 24h revert watch</span>
                              <span className="soft-tag">Pending</span>
                            </div>
                          </div>
                        )}

                        <form className="sheet-reply-row" onSubmit={handleOauthTweak}>
                          <input
                            value={oauthReply}
                            onChange={(e) => setOauthReply(e.target.value)}
                            placeholder="Ask Tota to tweak code or add a test (updates commit & resets approval)..."
                          />
                          <button type="submit" className="btn-calm sm">
                            Send
                          </button>
                        </form>

                        <div className="sheet-actions">
                          <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
                            <button
                              className="btn-calm"
                              onClick={() => {
                                setTakeoverOn((v) => !v);
                                showToast(
                                  !takeoverOn
                                    ? 'Paused run for local checkout: tota checkout run-1042'
                                    : 'Returned control to Triage-Agent',
                                );
                              }}
                            >
                              {takeoverOn ? 'Hand back to Tota' : 'Take over locally'}
                            </button>
                            <button
                              className="btn-calm"
                              onClick={() => showToast('Replaying pi session tree from Step 3...')}
                            >
                              Replay step
                            </button>
                            <span className="mono" style={{ color: 'var(--ink-3)' }}>
                              {oauthStale
                                ? `Approval reset · new commit ${oauthSha}`
                                : `Bound to ${oauthSha} · 1h 54m`}
                            </span>
                          </div>
                          <div style={{ display: 'flex', gap: 8 }}>
                            <button className="btn-calm" onClick={handleRejectAndTeach}>
                              Reject &amp; teach
                            </button>
                            {oauthStale && (
                              <button
                                className="btn-calm"
                                onClick={() => {
                                  setOauthStale(false);
                                  showToast(`Verified updated Evidence pack for ${oauthSha}`);
                                }}
                              >
                                Re-verify diff
                              </button>
                            )}
                            <button
                              className="btn-calm primary"
                              disabled={oauthStale || oauthApproved}
                              onClick={() => {
                                setOauthApproved(true);
                                showToast('Opened PR #1042 on acme/core-api');
                              }}
                            >
                              {oauthApproved ? 'PR #1042 opened' : 'Approve & open PR #1042'}
                            </button>
                          </div>
                        </div>
                      </div>
                    )}
                  </article>

                  {/* Plan Approval Gate */}
                  <article className={`task-item ${expanded.plan ? 'expanded' : ''}`}>
                    <button className="task-summary" onClick={() => toggleExpand('plan')}>
                      <span className={`ring-icon ${planApproved ? 'done' : 'plan'}`}>
                        {planApproved && <Check size={11} strokeWidth={3} />}
                      </span>
                      <div>
                        <div className="task-title">
                          Review plan before coding · Billing webhook queue (LIN-494)
                        </div>
                        <div className="task-meta">
                          <span>Touches migrations/** · paused before writing code</span>
                          <span className={`soft-tag ${planApproved ? 'sage' : 'blue'}`}>
                            {planApproved ? 'Coding started' : 'Plan gate'}
                          </span>
                        </div>
                      </div>
                      <span className="mono" style={{ color: 'var(--ink-3)' }}>
                        Est. $0.85
                      </span>
                    </button>

                    {expanded.plan && (
                      <div className="task-detail">
                        <p className="story-copy">
                          Because <span className="mono">LIN-494</span> adds a database migration, Tota paused
                          to confirm the approach before editing any files:
                        </p>
                        <div className="plan-box">
                          <div className="plan-step">
                            <strong>1.</strong>
                            <span>
                              Add <span className="mono">migrations/042_webhook_idempotency.sql</span> with a
                              unique key on <span className="mono">event_id</span>.
                            </span>
                          </div>
                          <div className="plan-step">
                            <strong>2.</strong>
                            <span>
                              Update <span className="mono">src/billing/queue.ts</span> to deduplicate retries.
                            </span>
                          </div>
                          <div className="plan-step">
                            <strong>3.</strong>
                            <span>Write a failing-then-passing concurrency test and open a Draft PR.</span>
                          </div>
                        </div>
                        <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
                          <button
                            className="btn-calm primary"
                            disabled={planApproved}
                            onClick={() => {
                              setPlanApproved(true);
                              toggleExpand('plan');
                              showToast('Plan approved — pi started implementing LIN-494');
                            }}
                          >
                            Approve plan &amp; start coding
                          </button>
                        </div>
                      </div>
                    )}
                  </article>

                  {/* Clarification Question */}
                  <article className={`task-item ${expanded.stripe ? 'expanded' : ''}`}>
                    <button className="task-summary" onClick={() => toggleExpand('stripe')}>
                      <span className={`ring-icon ${stripeResolved ? 'done' : 'attention'}`}>
                        {stripeResolved && <Check size={11} strokeWidth={3} />}
                      </span>
                      <div>
                        <div className="task-title">Quick question on Stripe webhook 504s (LIN-489)</div>
                        <div className="task-meta">
                          <span>Slack asked for a rollback, but Linear asks for exponential backoff</span>
                          <span className={`soft-tag ${stripeResolved ? 'sage' : 'amber'}`}>
                            {stripeResolved ? 'Answered' : 'Needs 1-click answer'}
                          </span>
                        </div>
                      </div>
                      <span className="mono" style={{ color: 'var(--ink-3)' }}>
                        6m ago
                      </span>
                    </button>

                    {expanded.stripe && (
                      <div className="task-detail">
                        <div className="compare-pair">
                          <div className="compare-box">
                            <strong>Slack · #eng-incidents (@maya)</strong>
                            "Can we just rollback the Stripe webhook handler for now?"
                          </div>
                          <div className="compare-box">
                            <strong>Linear · LIN-489 (High priority)</strong>
                            "Implement exponential backoff retry (max 3 attempts) on 504 timeout."
                          </div>
                        </div>
                        <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
                          <button
                            className="btn-calm"
                            onClick={() => {
                              setStripeResolved(true);
                              toggleExpand('stripe');
                              showToast('Resumed rollback per Slack and updated LIN-489');
                            }}
                          >
                            Rollback handler
                          </button>
                          <button
                            className="btn-calm primary"
                            onClick={() => {
                              setStripeResolved(true);
                              toggleExpand('stripe');
                              showToast('Resumed LIN-489 with exponential backoff and replied in Slack');
                            }}
                          >
                            Implement backoff (LIN-489)
                          </button>
                        </div>
                      </div>
                    )}
                  </article>
                </div>

                <div className="section-title">
                  <span>Working quietly</span>
                  <span>2 running</span>
                </div>
                <div className="task-list">
                  <article className="task-item" onClick={() => setView('chat')}>
                    <button className="task-summary">
                      <span className="ring-icon running" />
                      <div>
                        <div className="task-title">Reviewing PR #1045 for auth &amp; race conditions</div>
                        <div className="task-meta">
                          <span>Direct review task · Found 2 issues, testing fix on jwt.ts</span>
                          <span className="soft-tag blue">Open conversation</span>
                        </div>
                      </div>
                      <span className="mono" style={{ color: 'var(--ink-3)' }}>
                        $0.31
                      </span>
                    </button>
                  </article>
                </div>

                <div className="section-title">
                  <span>Finished today</span>
                  <span>Tracked post-PR</span>
                </div>
                <div className="task-list">
                  <article className="task-item">
                    <div className="task-summary" style={{ cursor: 'default' }}>
                      <span className="ring-icon done">
                        <Check size={11} strokeWidth={3} />
                      </span>
                      <div>
                        <div className="task-title" style={{ color: 'var(--ink-2)' }}>
                          Updated Stripe SDK types · PR #1041
                        </div>
                        <div className="task-meta">
                          <span>From #dev-updates · CI green · Merged &amp; deployed 42m ago</span>
                        </div>
                      </div>
                      <span className="mono" style={{ color: 'var(--ink-3)' }}>
                        $0.31
                      </span>
                    </div>
                  </article>
                </div>
              </section>
            )}

            {/* ==================================================
                VIEW 2: CODE & REVIEW (Backed by live pi --mode rpc)
                ================================================== */}
            {view === 'chat' && (
              <section>
                <div className="page-head">
                  <div>
                    <h1 className="page-h1">Code &amp; Review</h1>
                    <p className="page-sub">
                      Direct coding &amp; PR review sessions powered by{' '}
                      <span className="mono">pi --mode rpc</span> in <span className="mono">{harness.cwd}</span>.
                    </p>
                  </div>
                  <button
                    className="btn-calm primary"
                    onClick={() =>
                      showToast(`Posted ${stagedCount} review comments & pushed jwt.ts fix to PR #1045`)
                    }
                  >
                    Post review ({stagedCount})
                  </button>
                </div>

                <div className="session-pills">
                  <button className="session-pill active">PR #1045 · Auth review</button>
                  <button
                    className="session-pill"
                    onClick={() => {
                      setActiveRunId(null);
                      cmdRef.current?.focus();
                      showToast('Ready for a fresh pi session');
                    }}
                  >
                    + New pi session
                  </button>
                </div>

                <div className="chat-bubble me">
                  Review <strong>PR #1045</strong> for auth edge cases against <strong>LIN-482</strong> and
                  draft inline GitHub comments.
                </div>

                <div className="chat-bubble tota">
                  <div style={{ fontSize: 12, color: 'var(--ink-3)', marginBottom: 8 }}>
                    Read 4 changed files and LIN-482 in 11s · $0.18
                  </div>
                  I audited PR #1045 and found two issues worth addressing before merge:
                  <div className="finding-row crit">
                    <div>
                      <strong>src/auth/refresh.ts:42</strong> — Concurrent refresh calls can double-revoke an
                      active token.
                    </div>
                    <button
                      className="btn-calm sm"
                      onClick={() => {
                        setCritStaged((s) => !s);
                        setStagedCount((c) => (critStaged ? c - 1 : c + 1));
                      }}
                    >
                      {critStaged ? 'Staged ✓' : 'Stage comment'}
                    </button>
                  </div>
                  <div className="finding-row warn">
                    <div>
                      <strong>src/middleware/jwt.ts:19</strong> — Missing <span className="mono">aud</span>{' '}
                      claim validation for mobile tokens.
                    </div>
                    <button
                      className="btn-calm sm"
                      onClick={() => showToast('Auto-fix applied on branch agent/jwt-hardening')}
                    >
                      Fixed ✓
                    </button>
                  </div>
                </div>

                {liveMessages.map((msg) => (
                  <div key={msg.id} className={`chat-bubble ${msg.role}`}>
                    {msg.meta && (
                      <div style={{ fontSize: 11.5, color: 'var(--ink-3)', marginBottom: 6 }}>
                        {msg.meta}
                      </div>
                    )}
                    {msg.text}
                  </div>
                ))}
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
                      Plain-English rules for when Tota wakes up automatically—or runs in Shadow mode.
                    </p>
                  </div>
                  <button
                    className="btn-calm primary"
                    onClick={() => showToast('Opened routine builder')}
                  >
                    New routine
                  </button>
                </div>

                {[
                  {
                    title: 'Slack incident → Linear context → Draft PR',
                    desc: 'When @tota is mentioned in #eng-incidents, read the matching Linear ticket, run tests, and ask before opening a Ready PR.',
                    tag: 'Test',
                  },
                  {
                    title: 'Linear "auto-fix" label → Plan & implement',
                    desc: 'When an issue moves to Ready with auto-fix, pause for a Plan Gate if it touches auth or migrations.',
                    tag: 'Active · 11x today',
                  },
                  {
                    title: 'New GitHub PR → Calm security & logic review',
                    desc: 'Running in Shadow mode: drafts review comments privately in Tota without posting to GitHub yet.',
                    tag: 'Shadow mode',
                  },
                ].map((r, i) => (
                  <div className="calm-card" key={r.title}>
                    <div className="calm-card-row">
                      <div>
                        <div style={{ fontWeight: 600, fontSize: 14.5 }}>{r.title}</div>
                        <div style={{ fontSize: 13, color: 'var(--ink-2)', marginTop: 3 }}>{r.desc}</div>
                      </div>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                        {r.tag === 'Test' ? (
                          <button
                            className="btn-calm sm"
                            onClick={() =>
                              showToast('Simulated against last #eng-incidents message: matched LIN-482')
                            }
                          >
                            Test
                          </button>
                        ) : (
                          <span className={`soft-tag ${i === 1 ? 'sage' : 'blue'}`}>{r.tag}</span>
                        )}
                        <button
                          className={`toggle-pill ${routinesOn[i] ? '' : 'off'}`}
                          onClick={() =>
                            setRoutinesOn((prev) => prev.map((v, idx) => (idx === i ? !v : v)))
                          }
                        />
                      </div>
                    </div>
                  </div>
                ))}
              </section>
            )}

            {/* ==================================================
                VIEW 4: AGENTS & MEMORY
                ================================================== */}
            {view === 'agents' && (
              <section>
                <div className="page-head">
                  <div>
                    <h1 className="page-h1">Agents &amp; Memory</h1>
                    <p className="page-sub">
                      Backed by <span className="mono">pi --mode rpc</span> with isolated sandboxes and
                      auditable team memory.
                    </p>
                  </div>
                  <button
                    className="btn-calm primary"
                    onClick={() => {
                      setMemory((prev) => [
                        {
                          id: `m-${Date.now()}`,
                          rule: 'Always include a rollback SQL script alongside any new migration file.',
                          meta: 'Added by Jordan D. · Just now',
                          tag: 'New',
                          tone: 'blue',
                        },
                        ...prev,
                      ]);
                      showToast('Added new memory rule');
                    }}
                  >
                    + Add memory rule
                  </button>
                </div>

                <div className="compare-pair">
                  <div className="compare-box">
                    <strong>Budget &amp; loop limits</strong>
                    Max $2.00 per run · 15 steps · Halts automatically if CI fails 3 times in a row.
                  </div>
                  <div className="compare-box">
                    <strong>Pi harness &amp; sandbox</strong>
                    {harness.available
                      ? `${harness.binaryPath} (${harness.version}) · Isolated worktree · No egress`
                      : 'pi not detected in PATH · Install @mariozechner/pi-coding-agent'}
                  </div>
                </div>

                <div className="section-title">
                  <span>Learned memory &amp; team rules</span>
                  <span>Auditable · Scoped per repo</span>
                </div>

                <div className="calm-card">
                  {memory.map((item) => (
                    <div className="memory-item" key={item.id}>
                      <div>
                        <div style={{ fontWeight: 550, fontSize: 13.5 }}>{item.rule}</div>
                        <div style={{ fontSize: 12, color: 'var(--ink-3)', marginTop: 2 }}>{item.meta}</div>
                      </div>
                      <span className={`soft-tag ${item.tone === 'default' ? '' : item.tone}`}>
                        {item.tag}
                      </span>
                    </div>
                  ))}
                </div>
              </section>
            )}

            {/* ==================================================
                VIEW 5: OUTCOMES
                ================================================== */}
            {view === 'outcomes' && (
              <section>
                <div className="page-head">
                  <div>
                    <h1 className="page-h1">Outcomes</h1>
                    <p className="page-sub">
                      What actually got merged, how long review took, and every signed audit version.
                    </p>
                  </div>
                  <button
                    className="btn-calm"
                    onClick={() => showToast('Exported SHA-256 signed audit log')}
                  >
                    Export signed audit log
                  </button>
                </div>

                <div className="outcome-grid">
                  <div className="outcome-tile">
                    <div className="outcome-lbl">PR merge rate</div>
                    <div className="outcome-num">88.4%</div>
                    <div className="outcome-sub">38 of 43 merged</div>
                  </div>
                  <div className="outcome-tile">
                    <div className="outcome-lbl">24h revert rate</div>
                    <div className="outcome-num">2.1%</div>
                    <div className="outcome-sub">1 revert in 30d</div>
                  </div>
                  <div className="outcome-tile">
                    <div className="outcome-lbl">Median review</div>
                    <div className="outcome-num">4m 10s</div>
                    <div className="outcome-sub">With Evidence packs</div>
                  </div>
                  <div className="outcome-tile">
                    <div className="outcome-lbl">Cost / merged PR</div>
                    <div className="outcome-num">$0.58</div>
                    <div className="outcome-sub">$18.40 spent today</div>
                  </div>
                </div>

                <div className="section-title">
                  <span>Post-PR lifecycle history</span>
                </div>
                <div className="calm-card">
                  <div className="step-row">
                    <div>
                      <strong>Fix OAuth refresh race</strong> · <span className="mono">LIN-482</span>
                      <div style={{ fontSize: 12, color: 'var(--ink-3)' }}>
                        tota-bot · pol@v14 · mem@v8
                      </div>
                    </div>
                    <span className={`soft-tag ${oauthApproved ? 'sage' : 'amber'}`}>
                      {oauthApproved ? 'PR #1042 opened' : 'Awaiting approval'}
                    </span>
                  </div>
                  <div className="step-row">
                    <div>
                      <strong>Update Stripe SDK types</strong> · <span className="mono">PR #1041</span>
                      <div style={{ fontSize: 12, color: 'var(--ink-3)' }}>
                        tota-bot · pol@v14 · mem@v8 · $0.31
                      </div>
                    </div>
                    <span className="soft-tag sage">Merged &amp; deployed</span>
                  </div>
                  <div className="step-row">
                    <div>
                      <strong>Fix pagination cursor bug</strong> · <span className="mono">PR #1039</span>
                      <div style={{ fontSize: 12, color: 'var(--ink-3)' }}>
                        tota-bot · pol@v13 · mem@v7 · $0.64
                      </div>
                    </div>
                    <span className="soft-tag blue">CI green · In review</span>
                  </div>
                  <div className="step-row">
                    <div>
                      <strong>Migrate legacy auth middleware</strong> · <span className="mono">PR #1034</span>
                      <div style={{ fontSize: 12, color: 'var(--ink-3)' }}>
                        tota-bot · pol@v13 · mem@v6 · $1.18
                      </div>
                    </div>
                    <span className="soft-tag coral">Reverted · Auto-flagged</span>
                  </div>
                </div>
              </section>
            )}

            {/* ==================================================
                VIEW 6: TRUST & TOOLS
                ================================================== */}
            {view === 'trust' && (
              <section>
                <div className="page-head">
                  <div>
                    <h1 className="page-h1">Trust &amp; Tools</h1>
                    <p className="page-sub">
                      Connected workspaces, risk-based boundaries, and org-wide safety limits.
                    </p>
                  </div>
                </div>

                <div className="section-title">
                  <span>Connected tools</span>
                  <span>99.9% webhook health</span>
                </div>
                <div className="tool-grid">
                  <div className="tool-card">
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                      <strong>Slack</strong>
                      <span className="dot-live" />
                    </div>
                    <div style={{ fontSize: 12, color: 'var(--ink-2)', marginTop: 6 }}>
                      Workspace <span className="mono">acme-eng</span> · Watching{' '}
                      <span className="mono">#eng-incidents</span>
                    </div>
                  </div>
                  <div className="tool-card">
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                      <strong>Linear</strong>
                      <span className="dot-live" />
                    </div>
                    <div style={{ fontSize: 12, color: 'var(--ink-2)', marginTop: 6 }}>
                      Core Eng · Read issues &amp; update status to In Review
                    </div>
                  </div>
                  <div className="tool-card">
                    <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                      <strong>GitHub</strong>
                      <span className="dot-live" />
                    </div>
                    <div style={{ fontSize: 12, color: 'var(--ink-2)', marginTop: 6 }}>
                      3 repos · Push <span className="mono">agent/*</span> only · No direct merge to{' '}
                      <span className="mono">main</span>
                    </div>
                  </div>
                </div>

                <div className="section-title">
                  <span>Risk-based policies &amp; org safety</span>
                </div>
                <div className="calm-card">
                  <div className="step-row">
                    <div>
                      <strong>
                        Sensitive paths (<span className="mono">src/auth/**</span>,{' '}
                        <span className="mono">migrations/**</span>)
                      </strong>
                      <div style={{ fontSize: 12, color: 'var(--ink-3)' }}>
                        Requires Plan Gate before coding + SHA-bound PR approval by Engineering Lead
                      </div>
                    </div>
                    <span className="soft-tag amber">Plan + Lead</span>
                  </div>
                  <div className="step-row">
                    <div>
                      <strong>Large changes (&gt;200 lines or &gt;6 files)</strong>
                      <div style={{ fontSize: 12, color: 'var(--ink-3)' }}>
                        Pauses for Plan Gate before writing code
                      </div>
                    </div>
                    <span className="soft-tag blue">Plan Gate</span>
                  </div>
                  <div className="step-row">
                    <div>
                      <strong>Low-risk fixes (tests, docs, SDK types &lt;50 lines)</strong>
                      <div style={{ fontSize: 12, color: 'var(--ink-3)' }}>
                        Runs end-to-end and opens a Draft PR automatically
                      </div>
                    </div>
                    <span className="soft-tag sage">Autonomous</span>
                  </div>
                  <div className="step-row">
                    <div>
                      <strong>Cross-agent loop breaker &amp; org cap ($100/day)</strong>
                      <div style={{ fontSize: 12, color: 'var(--ink-3)' }}>
                        Halts if two agents exchange &gt;3 turns · Public Slack inputs sanitized
                      </div>
                    </div>
                    <span className="soft-tag sage">Protected</span>
                  </div>
                </div>
              </section>
            )}
          </div>
        </div>

        {/* Always-Ready Floating Command Pill */}
        <form className="floating-command" onSubmit={handleGlobalCommand}>
          <button type="button" className="mode-chip" onClick={cycleMode} title="Click to switch mode">
            {modeLabel}
          </button>
          <input
            ref={cmdRef}
            value={cmdInput}
            onChange={(e) => setCmdInput(e.target.value)}
            placeholder="Ask Tota (backed by pi) to code a feature, review PR #1045, or investigate..."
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
