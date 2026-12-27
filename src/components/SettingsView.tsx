import React, { useEffect, useState } from 'react';
import { Check, X } from 'lucide-react';
import type { Tota } from '../lib/useTota';
import { api, errorText } from '../lib/api';
import { baseName, money } from '../lib/format';
import { openLink, SavedInput, Setting, Toggle, useMarker } from './ui';

export type SettingsTab = 'agent' | 'workspace' | 'limits' | 'slack' | 'linear' | 'github';
const TABS: [SettingsTab, string][] = [
  ['agent', 'Agent'],
  ['workspace', 'Workspace'],
  ['limits', 'Limits'],
  ['slack', 'Slack'],
  ['linear', 'Linear'],
  ['github', 'GitHub'],
];

export default function SettingsView({ tota, tab, onTab }: { tota: Tota; tab: SettingsTab; onTab: (t: SettingsTab) => void }) {
  const tabs = useMarker<HTMLDivElement>();
  return (
    <section className="settings">
      <header className="page-head">
        <h1>Settings</h1>
      </header>
      <div className="tabs" role="tablist" ref={tabs}>
        {TABS.map(([id, name]) => (
          <button key={id} role="tab" aria-selected={tab === id} onClick={() => onTab(id)}>
            {name}
          </button>
        ))}
      </div>
      {tab === 'agent' && <AgentTab tota={tota} />}
      {tab === 'workspace' && <WorkspaceTab key={tota.workspace?.path} tota={tota} />}
      {tab === 'limits' && <LimitsTab tota={tota} />}
      {(tab === 'slack' || tab === 'linear') && <ServiceTab key={tab} tota={tota} kind={tab} />}
      {tab === 'github' && <GithubTab tota={tota} />}
    </section>
  );
}

const PROVIDERS = ['anthropic', 'openai', 'google', 'openrouter', 'groq', 'xai', 'mistral', 'deepseek'];

function AgentTab({ tota }: { tota: Tota }) {
  const pi = tota.pi;
  const [provider, setProvider] = useState('');
  const [model, setModel] = useState('');
  const [thinking, setThinking] = useState('medium');
  const [key, setKey] = useState('');
  const [busy, setBusy] = useState(false);
  const [test, setTest] = useState<{ ok: boolean; message: string } | null>(null);
  useEffect(() => {
    if (!pi) return;
    setProvider(pi.defaultProvider || pi.configuredProviders[0] || 'anthropic');
    setModel(pi.defaultModel);
    setThinking(pi.defaultThinkingLevel);
  }, [pi]);

  if (!pi) return <p className="dim">Checking your pi installation…</p>;
  if (!pi.binaryPath) {
    return (
      <div className="panel">
        <Setting
          title="Install pi"
          help={
            <>
              Tota runs tasks with pi, an open source coding agent. Run this in a terminal, then check again:
              <pre className="gate-code">npm install -g @mariozechner/pi-coding-agent</pre>
            </>
          }
        >
          <button className="btn primary" onClick={() => void tota.attempt(tota.refreshPi)}>
            Check again
          </button>
        </Setting>
      </div>
    );
  }

  const models = pi.models.filter((m) => m.provider === provider);
  const providers = [...new Set([...pi.configuredProviders, ...pi.models.map((m) => m.provider), ...PROVIDERS, provider])].filter(Boolean);
  const hasKey = pi.configuredProviders.includes(provider) || models.length > 0;

  const save = async () => {
    setBusy(true);
    setTest(null);
    try {
      if (key.trim()) await api.savePiKey(provider, key);
      await api.savePiSettings(provider, model, thinking);
      setKey('');
      await tota.refreshPi();
      setTest(await api.testPi(provider, model));
    } catch (e) {
      setTest({ ok: false, message: errorText(e) });
    }
    setBusy(false);
  };

  return (
    <>
      <div className="panel">
        <Setting title="Provider">
          <select
            className="field"
            aria-label="Provider"
            value={provider}
            onChange={(e) => {
              setProvider(e.target.value);
              setModel(pi.models.find((m) => m.provider === e.target.value)?.model ?? '');
              setKey('');
              setTest(null);
            }}
          >
            {providers.map((p) => (
              <option key={p}>{p}</option>
            ))}
          </select>
        </Setting>
        <Setting title="API key" help={hasKey ? 'A key is saved. Enter a new one to replace it.' : 'Saved in pi’s own auth file, readable only by you.'}>
          <input className="field" type="password" aria-label="API key" autoComplete="off" placeholder={hasKey ? '••••••••' : 'Paste key'} value={key} onChange={(e) => setKey(e.target.value)} />
        </Setting>
        <Setting title="Model" help={models.length === 0 ? 'Save a key first to see the list, or type a model name.' : undefined}>
          {models.length > 0 ? (
            <select className="field" aria-label="Model" value={model} onChange={(e) => setModel(e.target.value)}>
              {!models.some((m) => m.model === model) && <option value={model}>{model || 'Choose a model'}</option>}
              {models.map((m) => (
                <option key={m.model} value={m.model}>
                  {m.model}
                </option>
              ))}
            </select>
          ) : (
            <input className="field" aria-label="Model" value={model} onChange={(e) => setModel(e.target.value)} />
          )}
        </Setting>
        <Setting title="Thinking" help="More thinking is slower and costs more.">
          <select className="field" aria-label="Thinking" value={thinking} onChange={(e) => setThinking(e.target.value)}>
            {['off', 'minimal', 'low', 'medium', 'high', 'xhigh'].map((t) => (
              <option key={t}>{t}</option>
            ))}
          </select>
        </Setting>
        <div className="panel-foot">
          <span className={test ? (test.ok ? 'plus' : 'minus') : 'dim'}>
            {test && (test.ok ? <Check size={14} /> : <X size={14} />)}
            {test?.message ?? `pi ${pi.version}`}
          </span>
          <button className="btn primary" disabled={busy || !provider} onClick={() => void save()}>
            {busy ? 'Testing…' : 'Save and test'}
          </button>
        </div>
      </div>
      <p className="foot-note">
        Have a Claude, ChatGPT or Copilot subscription instead of a key? Run <code>pi</code> in a terminal, type <code>/login</code>, then
        reopen this page. These settings are shared with pi in your terminal.
      </p>
    </>
  );
}

function WorkspaceTab({ tota }: { tota: Tota }) {
  const ws = tota.workspace;
  const config = tota.config!;
  const [agents, setAgents] = useState(ws?.agentsMd ?? '');
  const [rule, setRule] = useState('');
  const [everywhere, setEverywhere] = useState(false);
  if (!ws?.exists) return <p className="dim">Open a project first.</p>;
  const rules = config.memory.filter((m) => !m.workspace || m.workspace === ws.path);
  return (
    <>
      <div className="panel">
        <Setting title="Setup command" help="Runs once in each task’s fresh copy of the project. $TOTA_WORKSPACE is your original folder.">
          <SavedInput
            className="mono"
            aria-label="Setup command"
            placeholder="bun install"
            value={config.workspaces[ws.path]?.setupCommand ?? ''}
            onSave={(setupCommand) => void tota.updateConfig({ workspaces: { ...config.workspaces, [ws.path]: { setupCommand } } })}
          />
        </Setting>
      </div>
      <h2>Rules for every task</h2>
      <div className="panel">
        {rules.map((m) => (
          <Setting key={m.id} title={m.rule} help={m.workspace ? `Only in ${ws.name}` : 'All projects'}>
            <button className="btn" onClick={() => void tota.updateConfig({ memory: config.memory.filter((x) => x.id !== m.id) })}>
              Remove
            </button>
          </Setting>
        ))}
        <form
          className="panel-foot"
          onSubmit={async (e) => {
            e.preventDefault();
            const next = { id: `m-${Date.now()}`, rule: rule.trim(), workspace: everywhere ? '' : ws.path, createdAt: Date.now() };
            if (next.rule && (await tota.updateConfig({ memory: [...config.memory, next] }))) setRule('');
          }}
        >
          <input className="field" aria-label="New rule" placeholder="Always add a test with a bug fix" value={rule} onChange={(e) => setRule(e.target.value)} />
          <label className="check">
            <input type="checkbox" checked={everywhere} onChange={(e) => setEverywhere(e.target.checked)} />
            All projects
          </label>
          <button className="btn" disabled={!rule.trim()}>
            Add rule
          </button>
        </form>
      </div>
      <h2>AGENTS.md</h2>
      <p className="dim">Project instructions, stored in the repository. Tasks see them once they are committed.</p>
      <textarea className="field mono" aria-label="AGENTS.md" rows={12} value={agents} onChange={(e) => setAgents(e.target.value)} />
      <div className="btns end">
        <button
          className="btn primary"
          disabled={agents === ws.agentsMd}
          onClick={() =>
            void tota.attempt(async () => {
              await api.saveAgentsMd(ws.path, agents);
              await tota.refreshWorkspace();
            }, 'AGENTS.md saved')
          }
        >
          Save AGENTS.md
        </button>
      </div>
    </>
  );
}

function LimitsTab({ tota }: { tota: Tota }) {
  const c = tota.config!;
  const number = (key: 'dailyCapUsd' | 'maxStepsPerRun' | 'maxConcurrent' | 'maxRoutineRunsPerDay', label: string, min: number) => (
    <SavedInput
      type="number"
      min={min}
      aria-label={label}
      value={String(c[key])}
      onSave={(v) => {
        const n = Number(v);
        if (v.trim() === '' || !Number.isFinite(n) || n < min) tota.say(`${label} must be at least ${min}`, true);
        else void tota.updateConfig({ [key]: key === 'dailyCapUsd' ? n : Math.round(n) });
      }}
    />
  );
  return (
    <>
      <div className="panel">
        <Setting title="Daily spending limit (USD)" help={`${money(tota.spentToday)} spent today. Based on pi’s cost estimates. 0 means no limit.`}>
          {number('dailyCapUsd', 'Daily limit', 0)}
        </Setting>
        <Setting title="Steps before checking in" help="A task asks you before taking more steps than this.">
          {number('maxStepsPerRun', 'Steps', 1)}
        </Setting>
        <Setting title="Tasks at the same time" help="Others wait in a queue.">
          {number('maxConcurrent', 'Tasks at the same time', 1)}
        </Setting>
        <Setting title="Routine tasks per day">{number('maxRoutineRunsPerDay', 'Routine tasks per day', 0)}</Setting>
      </div>
      <h2>Safety</h2>
      <div className="panel">
        <Setting title="Ask before editing sensitive files" help="One pattern per line. Changed files that match are also flagged in review.">
          <Toggle on={c.planGateSensitive} label="Ask before editing sensitive files" onChange={(v) => void tota.updateConfig({ planGateSensitive: v })} />
        </Setting>
        <Patterns value={c.sensitivePaths} onSave={(sensitivePaths) => void tota.updateConfig({ sensitivePaths })} />
        {tota.boot?.platform === 'macos' ? (
          <Setting
            title="Sandbox"
            help="Commands can write only to the task’s copy of the project, temp folders and package caches, and can’t read your keychain, model keys or other stored credentials. They can still use the network. Turn off only if a build tool needs more access."
          >
            <Toggle on={c.sandbox} label="Sandbox" onChange={(v) => void tota.updateConfig({ sandbox: v })} />
          </Setting>
        ) : (
          <Setting title="Sandbox" help="Only available on macOS. Here, a task’s commands run with your own permissions and can read your credentials.">
            <span className="tag">Not available</span>
          </Setting>
        )}
      </div>
      <h2>Notifications</h2>
      <div className="panel">
        <Setting title="Notify me when a task finishes or needs me">
          <Toggle on={c.notifications} label="Notifications" onChange={(v) => void tota.updateConfig({ notifications: v })} />
        </Setting>
      </div>
    </>
  );
}

function Patterns({ value, onSave }: { value: string[]; onSave: (v: string[]) => void }) {
  const text = value.join('\n');
  const [draft, setDraft] = useState(text);
  useEffect(() => setDraft(text), [text]);
  return (
    <textarea
      className="field mono patterns"
      aria-label="Sensitive file patterns"
      rows={Math.max(3, value.length)}
      value={draft}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => draft !== text && onSave(draft.split('\n').map((l) => l.trim()).filter(Boolean))}
    />
  );
}

function ServiceTab({ tota, kind }: { tota: Tota; kind: 'slack' | 'linear' }) {
  const c = tota.config!;
  const [token, setToken] = useState('');
  const [busy, setBusy] = useState(false);
  const name = kind === 'slack' ? 'Slack' : 'Linear';
  const demo = c.integrationMode === 'emulator';
  const saved = tota.secrets[kind];
  const feed = tota.inbox?.[kind];

  const save = async (value: string) => {
    setBusy(true);
    await tota.attempt(async () => {
      tota.setSecrets(await api.saveSecret(kind, value));
      setToken('');
      await tota.refreshInbox();
    });
    setBusy(false);
  };
  const set = async (change: Parameters<Tota['updateConfig']>[0]) => {
    if (await tota.updateConfig(change)) await tota.refreshInbox();
  };

  const status = tota.inboxLoading || busy
    ? 'Checking…'
    : feed?.error ?? (feed?.configured ? `Connected${feed.account ? ` to ${feed.account}` : ''}` : 'Not connected');

  return (
    <>
      <div className="panel">
        <Setting title="Status">
          <span className={feed?.error ? 'minus' : feed?.configured ? 'plus' : 'dim'}>{status}</span>
        </Setting>
        {!demo && (
          <Setting
            title={kind === 'slack' ? 'Bot token' : 'API key'}
            help={
              kind === 'slack' ? (
                <>
                  Create an app at{' '}
                  <button className="link" onClick={() => openLink('https://api.slack.com/apps')}>api.slack.com/apps</button> with the
                  scopes channels:read, channels:history, users:read and chat:write. Install it, then invite the bot to your channels.
                </>
              ) : (
                <>
                  Create one in{' '}
                  <button className="link" onClick={() => openLink('https://linear.app/settings/account/security')}>Linear’s security settings</button>.
                </>
              )
            }
          >
            <form
              className="inline-form"
              onSubmit={(e) => {
                e.preventDefault();
                void save(token);
              }}
            >
              <input className="field" type="password" autoComplete="off" aria-label={`${name} token`} placeholder={saved ? '••••••••' : kind === 'slack' ? 'xoxb-…' : 'lin_api_…'} value={token} onChange={(e) => setToken(e.target.value)} />
              <button className="btn primary" disabled={busy || !token.trim()}>
                Save
              </button>
              {saved && (
                <button type="button" className="btn" disabled={busy} onClick={() => void save('')}>
                  Disconnect
                </button>
              )}
            </form>
          </Setting>
        )}
        {kind === 'slack' ? (
          <Setting title="Channels in your inbox" help="Separate with commas. Leave empty for channels the bot has joined.">
            <SavedInput aria-label="Channels" placeholder="#engineering, #incidents" value={c.slackChannels} onSave={(slackChannels) => void set({ slackChannels })} />
          </Setting>
        ) : (
          <Setting title="Team" help="Team key, such as ENG. Leave empty for all teams.">
            <SavedInput aria-label="Team key" placeholder="ENG" value={c.linearTeam} onSave={(linearTeam) => void set({ linearTeam })} />
          </Setting>
        )}
      </div>
      <h2>For trying things out</h2>
      <div className="panel">
        <Setting title="Use demo data" help={<>Read Slack and Linear from the local emulator instead. Start it with <code>docker compose up -d</code>.</>}>
          <Toggle on={demo} label="Use demo data" onChange={(on) => void set({ integrationMode: on ? 'emulator' : 'live' })} />
        </Setting>
        {demo && (
          <Setting title="Emulator address">
            <SavedInput className="mono" aria-label="Emulator address" value={c.emulatorUrl} onSave={(emulatorUrl) => void set({ emulatorUrl })} />
          </Setting>
        )}
      </div>
    </>
  );
}

function GithubTab({ tota }: { tota: Tota }) {
  const gh = tota.inbox?.github;
  const ws = tota.workspace;
  return (
    <div className="panel">
      <Setting title="GitHub CLI" help={gh?.configured ? undefined : <>Tota uses your <code>gh</code> login. Run <code>gh auth login</code> in a terminal, then check again.</>}>
        <span className={gh?.error ? 'minus' : gh?.configured ? 'plus' : 'dim'}>
          {tota.inboxLoading ? 'Checking…' : gh?.error ?? (gh?.configured ? `Signed in as ${gh.account}` : 'Not signed in')}
        </span>
        <button className="btn" disabled={tota.inboxLoading} onClick={() => void tota.attempt(tota.refreshInbox)}>
          Check again
        </button>
      </Setting>
      <Setting title="Remote" help={ws ? baseName(ws.path) : undefined}>
        <span className="mono dim">{ws?.remoteUrl ?? 'None. Pull requests need an origin remote.'}</span>
      </Setting>
      <Setting title="Open pull requests as drafts">
        <Toggle on={tota.config!.githubDraftDefault} label="Open as drafts" onChange={(v) => void tota.updateConfig({ githubDraftDefault: v })} />
      </Setting>
    </div>
  );
}
