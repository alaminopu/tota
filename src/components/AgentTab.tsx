import React, { useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { Check, X } from 'lucide-react';
import type { Tota } from '../lib/useTota';
import { api, errorText } from '../lib/api';
import { openLink, Setting } from './ui';

const NAMES: Record<string, string> = {
  anthropic: 'Anthropic', openai: 'OpenAI', google: 'Google', openrouter: 'OpenRouter', groq: 'Groq', xai: 'xAI', mistral: 'Mistral',
  deepseek: 'DeepSeek', 'openai-codex': 'ChatGPT plan', 'github-copilot': 'GitHub Copilot plan',
};
const KEYED = ['anthropic', 'openai', 'google', 'openrouter', 'groq', 'xai', 'mistral', 'deepseek'];
const PLANS = [
  { id: 'openai-codex', name: 'ChatGPT', help: 'Use Codex models with your Plus, Pro or Business plan.' },
  { id: 'github-copilot', name: 'GitHub Copilot', help: 'Use the models included in your Copilot plan.' },
];
const label = (id: string) => NAMES[id] ?? id;

export default function AgentTab({ tota }: { tota: Tota }) {
  const pi = tota.pi;
  const [provider, setProvider] = useState('');
  const [model, setModel] = useState('');
  const [thinking, setThinking] = useState('medium');
  const [key, setKey] = useState('');
  const [busy, setBusy] = useState(false);
  const [signing, setSigning] = useState<string | null>(null);
  const [page, setPage] = useState<{ url: string; instructions: string } | null>(null);
  const [test, setTest] = useState<{ ok: boolean; message: string } | null>(null);
  useEffect(() => {
    if (!pi) return;
    setProvider(pi.defaultProvider || Object.keys(pi.recommended)[0] || pi.configuredProviders[0] || 'anthropic');
    setModel(pi.defaultModel);
    setThinking(pi.defaultThinkingLevel);
  }, [pi]);
  useEffect(() => {
    const sub = listen<{ url: string; instructions: string }>('tota:sign-in', ({ payload }) => setPage(payload));
    return () => void sub.then((off) => off());
  }, []);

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
  const providers = [...new Set([...Object.keys(pi.recommended), ...pi.configuredProviders, ...KEYED, provider])].filter(Boolean);
  const isPlan = PLANS.some((p) => p.id === provider);
  const signedIn = (id: string) => pi.kinds[id] === 'oauth';
  const hasKey = pi.kinds[provider] === 'api_key' || (models.length > 0 && !signedIn(provider));
  const best = pi.recommended[provider];

  const save = async (next = { provider, model, key: key.trim() }) => {
    setBusy(true);
    setTest(null);
    try {
      if (next.key) await api.savePiKey(next.provider, next.key);
      await api.savePiSettings(next.provider, next.model, thinking);
      setKey('');
      await tota.refreshPi();
      setTest(await api.testPi(next.provider, next.model));
    } catch (e) {
      setTest({ ok: false, message: errorText(e) });
    }
    setBusy(false);
  };

  const signIn = async (id: string) => {
    setSigning(id);
    setPage(null);
    const ok = await tota.attempt(() => api.signIn(id));
    setSigning(null);
    setPage(null);
    // Start using it right away, with its recommended model.
    if (ok) await save({ provider: id, model: '', key: '' });
  };

  const forget = (id: string) =>
    void tota.attempt(async () => {
      await api.removeProvider(id);
      if (provider === id) await api.savePiSettings(provider, '', thinking);
      setTest(null);
      await tota.refreshPi();
    });

  return (
    <>
      <h2>Use a plan you already pay for</h2>
      <div className="panel">
        {PLANS.map((p) => (
          <Setting
            key={p.id}
            title={p.name}
            help={
              signing === p.id ? (
                <>
                  Finish signing in in your browser.{' '}
                  {page?.instructions.startsWith('Enter code') && <strong className="mono">{page.instructions}. </strong>}
                  {page && (
                    <button className="link" onClick={() => openLink(page.url)}>
                      Open the page again
                    </button>
                  )}
                </>
              ) : (
                p.help
              )
            }
          >
            {signing === p.id ? (
              <button className="btn" onClick={() => void api.cancelSignIn()}>
                Cancel
              </button>
            ) : signedIn(p.id) ? (
              <>
                <span className="plus">{provider === p.id && pi.defaultProvider === p.id ? 'In use' : 'Signed in'}</span>
                <button className="btn" onClick={() => forget(p.id)}>
                  Sign out
                </button>
              </>
            ) : (
              <button className="btn" disabled={!!signing || busy} onClick={() => void signIn(p.id)}>
                Sign in
              </button>
            )}
          </Setting>
        ))}
        <Setting
          title="Claude"
          help={
            <>
              Anthropic{' '}
              <button className="link" onClick={() => openLink('https://code.claude.com/docs/en/legal-and-compliance')}>
                doesn’t let other apps
              </button>{' '}
              sign in with a Pro, Max or Ultra plan. Use an Anthropic API key below.
            </>
          }
        >
          <span className="tag">API key only</span>
        </Setting>
      </div>

      <h2>Model</h2>
      <div className="panel">
        <Setting title="Provider">
          <select
            className="field"
            aria-label="Provider"
            value={provider}
            onChange={(e) => {
              setProvider(e.target.value);
              setModel(e.target.value === pi.defaultProvider ? pi.defaultModel : '');
              setKey('');
              setTest(null);
            }}
          >
            {providers.map((p) => (
              <option key={p} value={p}>
                {label(p)}
                {pi.recommended[p] ? '' : ' (not set up)'}
              </option>
            ))}
          </select>
        </Setting>
        {!isPlan && (
          <Setting
            title="API key"
            help={signedIn(provider) ? 'Signed in through pi in your terminal. A key entered here replaces that.' : hasKey ? 'A key is saved. Enter a new one to replace it.' : 'Saved in pi’s own auth file, readable only by you.'}
          >
            <input className="field" type="password" aria-label="API key" autoComplete="off" placeholder={hasKey ? '••••••••' : 'Paste key'} value={key} onChange={(e) => setKey(e.target.value)} />
          </Setting>
        )}
        <Setting title="Model" help={model ? undefined : best ? 'Picks pi’s recommended model, and moves to newer ones as pi updates.' : 'Chosen for you once this provider is set up.'}>
          <select className="field" aria-label="Model" value={model} onChange={(e) => setModel(e.target.value)}>
            <option value="">{best ? `Automatic (${best})` : 'Automatic'}</option>
            {model && !models.some((m) => m.model === model) && <option value={model}>{model}</option>}
            {models.map((m) => (
              <option key={m.model} value={m.model}>
                {m.model}
              </option>
            ))}
          </select>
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
          <button className="btn primary" disabled={busy || !!signing || !provider || (isPlan && !signedIn(provider))} onClick={() => void save()}>
            {busy ? 'Testing…' : 'Save and test'}
          </button>
        </div>
      </div>
      <p className="foot-note">These settings are shared with pi in your terminal.</p>
    </>
  );
}
