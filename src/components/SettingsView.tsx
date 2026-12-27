import React, { useEffect, useState } from 'react';
import { Check, KeyRound, RefreshCw, Shield, Terminal, Wrench } from 'lucide-react';
import {
  saveAgentsMd,
  savePiApiKey,
  savePiSettings,
  testPiConnection,
  type BacklotSnapshot,
  type PiConfig,
  type PiTestResult,
  type TotaState,
  type WorkspaceSnapshot,
} from '../lib/bridge';

export type SettingsTab = 'pi' | 'slack' | 'linear' | 'github' | 'guardrails';

interface SettingsViewProps {
  tab: SettingsTab;
  onTabChange: (tab: SettingsTab) => void;
  state: TotaState;
  persist: (updater: (prev: TotaState) => TotaState) => void;
  workspace: WorkspaceSnapshot | null;
  backlot: BacklotSnapshot | null;
  piConfig: PiConfig | null;
  onRefreshAll: () => Promise<void>;
  showToast: (msg: string) => void;
}

const KNOWN_PROVIDERS = ['anthropic', 'openai', 'google', 'openrouter', 'groq', 'xai', 'mistral'];

export default function SettingsView({
  tab,
  onTabChange,
  state,
  persist,
  workspace,
  backlot,
  piConfig,
  onRefreshAll,
  showToast,
}: SettingsViewProps) {
  // pi harness local form synced to ~/.pi/agent/settings.json
  const [provider, setProvider] = useState(piConfig?.defaultProvider ?? '');
  const [model, setModel] = useState(piConfig?.defaultModel ?? '');
  const [thinking, setThinking] = useState(piConfig?.defaultThinkingLevel ?? 'medium');
  const [testingPi, setTestingPi] = useState(false);
  const [piTestResult, setPiTestResult] = useState<PiTestResult | null>(null);

  // API key drawer for ~/.pi/agent/auth.json
  const [keyProvider, setKeyProvider] = useState('anthropic');
  const [keyInput, setKeyInput] = useState('');
  const [savingKey, setSavingKey] = useState(false);

  // Memory & AGENTS.md
  const [agentsDraft, setAgentsDraft] = useState(workspace?.agentsMd ?? '');
  const [newRuleText, setNewRuleText] = useState('');

  useEffect(() => {
    if (piConfig) {
      setProvider(piConfig.defaultProvider);
      setModel(piConfig.defaultModel);
      setThinking(piConfig.defaultThinkingLevel || 'medium');
    }
  }, [piConfig]);

  useEffect(() => {
    setAgentsDraft(workspace?.agentsMd ?? '');
  }, [workspace?.agentsMd]);

  const modelsForProvider = (piConfig?.models ?? []).filter(
    (m) => !provider || m.provider === provider,
  );

  const handleSavePiDefaults = async (e: React.FormEvent) => {
    e.preventDefault();
    try {
      await savePiSettings(provider, model, thinking);
      await onRefreshAll();
      showToast('Saved defaults to ~/.pi/agent/settings.json');
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    }
  };

  const handleSaveApiKey = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!keyInput.trim()) return;
    setSavingKey(true);
    try {
      await savePiApiKey(keyProvider, keyInput.trim());
      setKeyInput('');
      await onRefreshAll();
      showToast(`Saved ${keyProvider} API key to ~/.pi/agent/auth.json`);
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    } finally {
      setSavingKey(false);
    }
  };

  const handleTestPi = async () => {
    setTestingPi(true);
    setPiTestResult(null);
    try {
      const res = await testPiConnection(
        workspace?.path ?? state.activeWorkspace,
        provider || undefined,
        model || undefined,
        thinking || undefined,
      );
      setPiTestResult(res);
    } catch (err) {
      setPiTestResult({
        ok: false,
        message: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setTestingPi(false);
    }
  };

  const handleSaveAgentsMd = async () => {
    if (!workspace) return;
    try {
      await saveAgentsMd(workspace.path, agentsDraft);
      await onRefreshAll();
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
    showToast('Added rule to ~/.tota/state.json');
  };

  return (
    <section>
      <div className="page-head">
        <div>
          <h1 className="page-h1">Settings</h1>
          <p className="page-sub">
            Configure the <span className="mono">pi</span> coding harness, Slack, Linear, GitHub, and safety guardrails in one place.
          </p>
        </div>
        <button className="btn-calm" onClick={() => void onRefreshAll()}>
          <RefreshCw size={13} />
          Reload status
        </button>
      </div>

      {/* Unified Settings Sub-navigation */}
      <div className="settings-tabs">
        <button
          className={`settings-tab ${tab === 'pi' ? 'active' : ''}`}
          onClick={() => onTabChange('pi')}
        >
          <Terminal size={14} />
          pi Harness
        </button>
        <button
          className={`settings-tab ${tab === 'slack' ? 'active' : ''}`}
          onClick={() => onTabChange('slack')}
        >
          Slack
          <span className={backlot?.connected ? 'dot-live' : 'dot-off'} />
        </button>
        <button
          className={`settings-tab ${tab === 'linear' ? 'active' : ''}`}
          onClick={() => onTabChange('linear')}
        >
          Linear
          <span className={backlot?.connected ? 'dot-live' : 'dot-off'} />
        </button>
        <button
          className={`settings-tab ${tab === 'github' ? 'active' : ''}`}
          onClick={() => onTabChange('github')}
        >
          GitHub
          <span className={workspace?.ghAvailable || backlot?.connected ? 'dot-live' : 'dot-off'} />
        </button>
        <button
          className={`settings-tab ${tab === 'guardrails' ? 'active' : ''}`}
          onClick={() => onTabChange('guardrails')}
        >
          <Shield size={14} />
          Guardrails &amp; Memory
        </button>
      </div>

      {/* ======================================================
          TAB 1: pi HARNESS SETTINGS (~/.pi/agent/settings.json & auth.json)
          ====================================================== */}
      {tab === 'pi' && (
        <div>
          <div className="calm-card" style={{ marginBottom: 16 }}>
            <div className="step-row" style={{ paddingTop: 0 }}>
              <div>
                <strong>pi Binary</strong>
                <div className="mono" style={{ fontSize: 11.5, color: 'var(--ink-3)', marginTop: 2 }}>
                  {piConfig?.binaryPath ?? 'Not found in PATH'} · Config: {piConfig?.settingsPath ?? '~/.pi/agent/settings.json'}
                </div>
              </div>
              <span className={`soft-tag ${piConfig?.binaryPath ? 'sage' : 'coral'}`}>
                {piConfig?.binaryPath ? `v${piConfig.version ?? 'installed'}` : 'Missing'}
              </span>
            </div>
            <div className="step-row">
              <div>
                <strong>Authenticated providers</strong>
                <div style={{ fontSize: 12, color: 'var(--ink-3)', marginTop: 2 }}>
                  Read from <span className="mono">~/.pi/agent/auth.json</span> (keys never displayed)
                </div>
              </div>
              <div style={{ display: 'flex', gap: 6, flexWrap: 'wrap' }}>
                {(piConfig?.configuredProviders ?? []).length > 0 ? (
                  piConfig!.configuredProviders.map((p) => (
                    <span key={p} className="soft-tag sage mono">
                      <Check size={11} /> {p}
                    </span>
                  ))
                ) : (
                  <span className="soft-tag coral">None configured</span>
                )}
              </div>
            </div>
          </div>

          <div className="section-title">
            <span>Default model &amp; thinking level</span>
            <span className="mono">{piConfig?.models.length ?? 0} models available</span>
          </div>

          <form className="calm-card" onSubmit={handleSavePiDefaults} style={{ marginBottom: 18 }}>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1.4fr 0.8fr', gap: 10 }}>
              <div>
                <div className="field-label">Provider</div>
                <select
                  className="field-input mono"
                  value={provider}
                  onChange={(e) => {
                    const nextP = e.target.value;
                    setProvider(nextP);
                    const first = (piConfig?.models ?? []).find((m) => m.provider === nextP);
                    if (first) setModel(first.model);
                  }}
                >
                  <option value="">Select provider…</option>
                  {Array.from(
                    new Set([
                      ...(piConfig?.configuredProviders ?? []),
                      ...KNOWN_PROVIDERS,
                      ...(provider ? [provider] : []),
                    ]),
                  ).map((p) => (
                    <option key={p} value={p}>
                      {p}
                    </option>
                  ))}
                </select>
              </div>

              <div>
                <div className="field-label">Model</div>
                {modelsForProvider.length > 0 ? (
                  <select
                    className="field-input mono"
                    value={model}
                    onChange={(e) => setModel(e.target.value)}
                  >
                    {!modelsForProvider.some((m) => m.model === model) && model && (
                      <option value={model}>{model}</option>
                    )}
                    {modelsForProvider.map((m) => (
                      <option key={`${m.provider}/${m.model}`} value={m.model}>
                        {m.model} ({m.context})
                      </option>
                    ))}
                  </select>
                ) : (
                  <input
                    className="field-input mono"
                    value={model}
                    onChange={(e) => setModel(e.target.value)}
                    placeholder="e.g. claude-sonnet-4-5 or gpt-4o"
                  />
                )}
              </div>

              <div>
                <div className="field-label">Thinking</div>
                <select
                  className="field-input mono"
                  value={thinking}
                  onChange={(e) => setThinking(e.target.value)}
                >
                  <option value="off">off</option>
                  <option value="minimal">minimal</option>
                  <option value="low">low</option>
                  <option value="medium">medium</option>
                  <option value="high">high</option>
                </select>
              </div>
            </div>

            <div
              style={{
                display: 'flex',
                justifyContent: 'space-between',
                alignItems: 'center',
                marginTop: 14,
                gap: 10,
              }}
            >
              <button
                type="button"
                className="btn-calm"
                disabled={testingPi}
                onClick={() => void handleTestPi()}
              >
                <Wrench size={13} />
                {testingPi ? 'Testing pi…' : 'Test pi connection'}
              </button>
              <button type="submit" className="btn-calm primary">
                Save pi settings
              </button>
            </div>

            {piTestResult && (
              <div
                style={{
                  marginTop: 12,
                  padding: '10px 12px',
                  borderRadius: 9,
                  fontSize: 12.5,
                  background: piTestResult.ok ? 'var(--sage-bg)' : 'var(--coral-bg)',
                  color: piTestResult.ok ? 'var(--sage)' : 'var(--coral)',
                }}
              >
                {piTestResult.message}
              </div>
            )}
          </form>

          <div className="section-title">
            <span>Add or update provider API key</span>
            <span className="mono">Stored in ~/.pi/agent/auth.json (0600)</span>
          </div>

          <form className="calm-card" onSubmit={handleSaveApiKey}>
            <div style={{ display: 'grid', gridTemplateColumns: '160px 1fr auto', gap: 10, alignItems: 'end' }}>
              <div>
                <div className="field-label">Provider</div>
                <select
                  className="field-input mono"
                  value={keyProvider}
                  onChange={(e) => setKeyProvider(e.target.value)}
                >
                  {KNOWN_PROVIDERS.map((p) => (
                    <option key={p} value={p}>
                      {p}
                    </option>
                  ))}
                </select>
              </div>
              <div>
                <div className="field-label">API Key</div>
                <input
                  className="field-input mono"
                  type="password"
                  value={keyInput}
                  onChange={(e) => setKeyInput(e.target.value)}
                  placeholder={`Paste ${keyProvider} API key…`}
                />
              </div>
              <button type="submit" className="btn-calm primary" disabled={savingKey || !keyInput.trim()}>
                <KeyRound size={13} />
                {savingKey ? 'Saving…' : 'Save key'}
              </button>
            </div>
          </form>
        </div>
      )}

      {/* ======================================================
          TAB 2: SLACK SETTINGS
          ====================================================== */}
      {tab === 'slack' && (
        <div>
          <div className="calm-card" style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
            <div className="step-row" style={{ paddingTop: 0 }}>
              <div>
                <strong>Source mode</strong>
                <div style={{ fontSize: 12, color: 'var(--ink-3)' }}>
                  Use local Docker Backlot emulator or a live Slack workspace
                </div>
              </div>
              <select
                className="field-input"
                style={{ width: 210 }}
                value={state.integrationMode}
                onChange={(e) =>
                  persist((p) => ({
                    ...p,
                    integrationMode: e.target.value === 'live' ? 'live' : 'backlot',
                  }))
                }
              >
                <option value="backlot">Backlot Emulator (Local)</option>
                <option value="live">Live Slack Workspace</option>
              </select>
            </div>

            {state.integrationMode === 'backlot' ? (
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
                <div>
                  <div className="field-label">Backlot Base URL</div>
                  <input
                    className="field-input mono"
                    value={state.backlotUrl}
                    onChange={(e) => persist((p) => ({ ...p, backlotUrl: e.target.value }))}
                  />
                </div>
                <div>
                  <div className="field-label">Backlot Token</div>
                  <input
                    className="field-input mono"
                    value={state.backlotToken}
                    onChange={(e) => persist((p) => ({ ...p, backlotToken: e.target.value }))}
                  />
                </div>
              </div>
            ) : (
              <div>
                <div className="field-label">Slack Bot Token / Incoming Webhook</div>
                <input
                  className="field-input mono"
                  type="password"
                  value={state.slackWebhook}
                  onChange={(e) => persist((p) => ({ ...p, slackWebhook: e.target.value }))}
                  placeholder="xoxb-... or https://hooks.slack.com/..."
                />
              </div>
            )}

            <div>
              <div className="field-label">Watched channels</div>
              <input
                className="field-input mono"
                value={state.slackChannels}
                onChange={(e) => persist((p) => ({ ...p, slackChannels: e.target.value }))}
                placeholder="#general, #eng-incidents"
              />
            </div>

            <div className="step-row" style={{ paddingBottom: 0 }}>
              <span>
                {backlot?.connected
                  ? `Connected to Backlot · ${backlot.channels.length} channels (${backlot.slackCount} messages)`
                  : 'Backlot disconnected — start docker compose up -d'}
              </span>
              <button className="btn-calm sm primary" onClick={() => void onRefreshAll()}>
                Sync Slack
              </button>
            </div>
          </div>
        </div>
      )}

      {/* ======================================================
          TAB 3: LINEAR SETTINGS
          ====================================================== */}
      {tab === 'linear' && (
        <div className="calm-card" style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
          <div className="step-row" style={{ paddingTop: 0 }}>
            <div>
              <strong>Linear endpoint</strong>
              <div className="mono" style={{ fontSize: 11.5, color: 'var(--ink-3)' }}>
                {state.integrationMode === 'backlot'
                  ? `${state.backlotUrl}/linear/graphql`
                  : 'https://api.linear.app/graphql'}
              </div>
            </div>
            <span className={`soft-tag ${backlot?.connected ? 'sage' : 'coral'}`}>
              {backlot?.connected ? `${backlot.linearCount} issues synced` : 'Offline'}
            </span>
          </div>

          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
            <div>
              <div className="field-label">Team key</div>
              <input
                className="field-input mono"
                value={state.linearTeam}
                onChange={(e) => persist((p) => ({ ...p, linearTeam: e.target.value }))}
                placeholder="e.g. ENG"
              />
            </div>
            <div>
              <div className="field-label">Live Linear API key (used in Live mode)</div>
              <input
                className="field-input mono"
                type="password"
                value={state.linearApiKey}
                onChange={(e) => persist((p) => ({ ...p, linearApiKey: e.target.value }))}
                placeholder="lin_api_..."
              />
            </div>
          </div>

          <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
            <button className="btn-calm sm primary" onClick={() => void onRefreshAll()}>
              Test &amp; sync Linear
            </button>
          </div>
        </div>
      )}

      {/* ======================================================
          TAB 4: GITHUB SETTINGS
          ====================================================== */}
      {tab === 'github' && (
        <div className="calm-card" style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
          <div className="step-row" style={{ paddingTop: 0 }}>
            <div>
              <strong>GitHub CLI (`gh`)</strong>
              <div className="mono" style={{ fontSize: 11.5, color: 'var(--ink-3)' }}>
                {workspace?.remoteUrl ?? workspace?.path ?? 'No git remote'}
              </div>
            </div>
            <span className={`soft-tag ${workspace?.ghAvailable ? 'sage' : 'coral'}`}>
              {workspace?.ghAvailable ? 'Authenticated' : 'Run gh auth login'}
            </span>
          </div>

          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
            <div>
              <div className="field-label">Default base branch for PRs</div>
              <input
                className="field-input mono"
                value={state.githubBaseBranch}
                onChange={(e) => persist((p) => ({ ...p, githubBaseBranch: e.target.value }))}
              />
            </div>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', paddingTop: 18 }}>
              <span style={{ fontSize: 13 }}>Open PRs as Draft by default</span>
              <button
                className={`toggle-pill ${state.githubDraftDefault ? '' : 'off'}`}
                onClick={() =>
                  persist((p) => ({ ...p, githubDraftDefault: !p.githubDraftDefault }))
                }
              />
            </div>
          </div>

          {backlot?.connected && backlot.repos.length > 0 && (
            <div className="step-row" style={{ paddingBottom: 0 }}>
              <span>Backlot emulated repos</span>
              <div style={{ display: 'flex', gap: 6 }}>
                {backlot.repos.map((r) => (
                  <span key={r.fullName} className="soft-tag mono">
                    {r.fullName}
                  </span>
                ))}
              </div>
            </div>
          )}
        </div>
      )}

      {/* ======================================================
          TAB 5: GUARDRAILS, BUDGETS & MEMORY / AGENTS.md
          ====================================================== */}
      {tab === 'guardrails' && (
        <div>
          <div className="calm-card" style={{ display: 'flex', flexDirection: 'column', gap: 12, marginBottom: 20 }}>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
              <div>
                <div className="field-label">Daily org spend cap (USD)</div>
                <input
                  className="field-input mono"
                  type="number"
                  min={1}
                  step={1}
                  value={state.dailyCapUsd}
                  onChange={(e) =>
                    persist((p) => ({ ...p, dailyCapUsd: Number(e.target.value) || 25 }))
                  }
                />
              </div>
              <div>
                <div className="field-label">Max tool steps per run</div>
                <input
                  className="field-input mono"
                  type="number"
                  min={1}
                  max={100}
                  value={state.maxStepsPerRun}
                  onChange={(e) =>
                    persist((p) => ({ ...p, maxStepsPerRun: Number(e.target.value) || 15 }))
                  }
                />
              </div>
            </div>

            <div className="step-row" style={{ paddingBottom: 0 }}>
              <div>
                <strong>Plan gate on sensitive paths</strong>
                <div style={{ fontSize: 12, color: 'var(--ink-3)' }}>
                  Require approval before editing auth or migration files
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

          <div className="section-title">
            <span>Team memory rules (injected into every pi run)</span>
          </div>
          <form onSubmit={handleAddMemoryRule} style={{ display: 'flex', gap: 8, marginBottom: 12 }}>
            <input
              className="field-input"
              value={newRuleText}
              onChange={(e) => setNewRuleText(e.target.value)}
              placeholder="Add a rule (e.g. Always run bun run build before finishing)…"
            />
            <button type="submit" className="btn-calm primary">
              Add rule
            </button>
          </form>

          <div className="calm-card" style={{ marginBottom: 20 }}>
            {state.memory.length > 0 ? (
              state.memory.map((item) => (
                <div className="memory-item" key={item.id}>
                  <div>
                    <div style={{ fontWeight: 550, fontSize: 13.5 }}>{item.rule}</div>
                    <div style={{ fontSize: 12, color: 'var(--ink-3)', marginTop: 2 }}>
                      Scope: {item.scope}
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
              <div style={{ fontSize: 13, color: 'var(--ink-2)' }}>No custom rules yet.</div>
            )}
          </div>

          <div className="section-title">
            <span>Repository AGENTS.md ({workspace?.name}/AGENTS.md)</span>
            <button className="btn-calm sm primary" onClick={() => void handleSaveAgentsMd()}>
              Save AGENTS.md
            </button>
          </div>
          <textarea
            className="field-textarea"
            value={agentsDraft}
            onChange={(e) => setAgentsDraft(e.target.value)}
            placeholder="# Project instructions for pi and Tota…"
          />
        </div>
      )}
    </section>
  );
}
