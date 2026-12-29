import React, { useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { BadgeCheck, Brain, Check, CircleCheck, Cloud, Cpu, KeyRound, LogIn, LogOut, RefreshCw, Terminal, X } from 'lucide-react';
import type { Tota } from '../lib/useTota';
import { CLAUDE_CODE, CLAUDE_MODELS, modelName, usesClaudeCode } from '../lib/agent';
import { api, errorText } from '../lib/api';
import Logo from './Logo';
import { Act, Bit, Bits, Head } from './marks';
import Picker from './Picker';
import { openLink, Setting, still } from './ui';

const NAMES: Record<string, string> = {
  anthropic: 'Anthropic', openai: 'OpenAI', google: 'Google', openrouter: 'OpenRouter', groq: 'Groq', xai: 'xAI', mistral: 'Mistral',
  deepseek: 'DeepSeek', 'openai-codex': 'ChatGPT plan', 'github-copilot': 'GitHub Copilot plan', 'google-ai-ultra': 'Google AI Ultra plan', [CLAUDE_CODE]: 'Claude Code',
};
const KEYED = ['anthropic', 'openai', 'google', 'openrouter', 'groq', 'xai', 'mistral', 'deepseek'];
export const PLANS = [
  { id: 'openai-codex', name: 'ChatGPT', help: 'Plus, Pro or Business' },
  { id: 'github-copilot', name: 'GitHub Copilot', help: 'Your Copilot plan' },
];
const InUse = ({ on, otherwise = 'Signed in' }: { on: boolean; otherwise?: string }) =>
  on ? <span className="tag mark sage"><Check size={13} /><span>In use</span></span> : <Bit icon={CircleCheck} tone="sage" name={otherwise} />;
const THINKING = ['off', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max'];
const label = (id: string) => NAMES[id] ?? id;

export default function AgentTab({ tota }: { tota: Tota }) {
  const pi = tota.pi;
  const c = tota.config!;
  const claudeCode = usesClaudeCode(c);
  const [provider, setProvider] = useState('');
  const [model, setModel] = useState('');
  const [thinking, setThinking] = useState('medium');
  const [key, setKey] = useState('');
  const keyField = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [signing, setSigning] = useState<string | null>(null);
  const [page, setPage] = useState<{ url: string; instructions: string } | null>(null);
  const [test, setTest] = useState<{ ok: boolean; message: string } | null>(null);
  useEffect(() => {
    // A key being typed belongs to the provider chosen next to it.
    if (!pi || key) return;
    setProvider(claudeCode ? CLAUDE_CODE : pi.defaultProvider || Object.keys(pi.recommended)[0] || pi.configuredProviders[0] || 'anthropic');
    setModel(claudeCode ? c.claudeModel : pi.defaultModel);
    setThinking(claudeCode ? c.claudeEffort : pi.defaultThinkingLevel);
  }, [pi, claudeCode, c.claudeModel, c.claudeEffort]);
  useEffect(() => {
    const sub = listen<{ url: string; instructions: string }>('tota:sign-in', ({ payload }) => setPage(payload));
    return () => void sub.then((off) => off());
  }, []);

  if (!pi) return <p className="dim">Checking your pi installation…</p>;
  if (!pi.binaryPath || pi.outdated) {
    return (
      <div className="panel">
        <Setting
          title={pi.outdated ? 'Update pi' : 'Install pi'}
          help={
            <>
              {pi.outdated
                ? `pi ${pi.version} is no longer updated: the project moved to a new package. Your keys and settings are kept.`
                : 'Tota’s tools come from pi, an open source coding agent. It is needed for Claude Code too.'}{' '}
              Run this in a terminal, then check again:
              <pre className="gate-code">
                {pi.outdated && 'npm uninstall -g @mariozechner/pi-coding-agent\n'}npm install -g @earendil-works/pi-coding-agent
              </pre>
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
  const providers = [...new Set([...Object.keys(pi.recommended), ...pi.models.map((m) => m.provider), ...pi.configuredProviders, ...KEYED, provider])].filter((p) => p && p !== CLAUDE_CODE);
  if (pi.claudeCode.signedIn || provider === CLAUDE_CODE) providers.unshift(CLAUDE_CODE);
  const here = provider === CLAUDE_CODE;
  /** pi keeps its own choice while Claude Code does the work. */
  const inUse = (id: string) => (id === CLAUDE_CODE ? claudeCode : !claudeCode && pi.defaultProvider === id);
  const isPlan = here || provider === 'google-ai-ultra' || PLANS.some((p) => p.id === provider);
  const signedIn = (id: string) => pi.kinds[id] === 'oauth';
  const hasKey = pi.kinds[provider] === 'api_key' || (models.length > 0 && !signedIn(provider));
  const best = pi.recommended[provider];
  // Providers added by a pi package come without a recommendation, so the user picks.
  const mustPick = !here && !best && models.length > 0;

  const claudeKey = pi.kinds.anthropic === 'api_key' || (!!pi.recommended.anthropic && !signedIn('anthropic'));

  const addClaudeKey = () => {
    if (provider !== 'anthropic') setKey('');
    setProvider('anthropic');
    setModel('');
    setTest(null);
    // The field may only appear with this provider.
    requestAnimationFrame(() => {
      keyField.current?.scrollIntoView({ block: 'center', behavior: still() ? 'instant' : 'smooth' });
      keyField.current?.focus({ preventScroll: true });
    });
  };

  const choose = (id: string) => {
    const now = id === CLAUDE_CODE;
    setProvider(id);
    setModel(now ? c.claudeModel : id === pi.defaultProvider ? pi.defaultModel : '');
    // They count thinking in different steps.
    if (now !== here) setThinking(now ? c.claudeEffort : pi.defaultThinkingLevel);
    setKey('');
    setTest(null);
  };

  const save = async (next = { provider, model, key: key.trim() }) => {
    setBusy(true);
    setTest(null);
    const claude = next.provider === CLAUDE_CODE;
    try {
      const level = claude === here ? thinking : claude ? c.claudeEffort : pi.defaultThinkingLevel;
      if (claude) {
        if (!(await tota.updateConfig({ agent: CLAUDE_CODE, claudeModel: next.model, claudeEffort: level }))) return setBusy(false);
        setProvider(CLAUDE_CODE);
        setTest(await api.testPi(CLAUDE_CODE, next.model));
        return setBusy(false);
      }
      if (next.key) await api.savePiKey(next.provider, next.key);
      await api.savePiSettings(next.provider, next.model, level);
      if (claudeCode && !(await tota.updateConfig({ agent: '' }))) return setBusy(false);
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
      if (pi.defaultProvider === id) await api.savePiSettings(id, '', pi.defaultThinkingLevel);
      setTest(null);
      await tota.refreshPi();
    });

  return (
    <>
      <Head icon={BadgeCheck} tone="sage">Use a plan you already pay for</Head>
      <div className="panel">
        <Setting
          icon={Terminal}
          tone="coral"
          title="Claude Code"
          help={
            !pi.claudeCode.installed ? (
              <>
                <button className="link" onClick={() => openLink('https://code.claude.com/docs/en/setup')}>
                  Install it
                </button>{' '}
                and sign in there, then check again.
              </>
            ) : pi.claudeCode.unknown ? (
              <>
                It didn’t say whether you are signed in. Check again, or run <code>claude update</code> in a terminal.
              </>
            ) : !pi.claudeCode.signedIn ? (
              <>
                Run <code>claude</code> in a terminal and sign in there, then check again.
              </>
            ) : pi.claudeCode.plan === null ? (
              'Signed in on this computer. Anthropic bills what you use.'
            ) : (
              <Bits>
                <Bit icon={BadgeCheck} tone="sage" name="Your plan">{pi.claudeCode.plan ? `${pi.claudeCode.plan[0].toUpperCase() + pi.claudeCode.plan.slice(1)} plan` : 'Claude plan'}</Bit>
                <Bit icon={KeyRound} name="Sign-in">Sign-in stays there</Bit>
              </Bits>
            )
          }
          more="Tasks run with the Claude Code on this computer, and count toward the limits of the account you signed in with there. Tota gives it its own tools, so approvals and the sandbox work the same. Your Claude Code settings, hooks, skills and servers are not used. Tota never sees your sign-in."
        >
          {!pi.claudeCode.signedIn ? (
            <button className="btn" onClick={() => void tota.attempt(tota.refreshPi)}>
              <RefreshCw size={14} />
              Check again
            </button>
          ) : claudeCode ? (
            <InUse on />
          ) : (
            <button className="btn primary" disabled={busy || !!signing} onClick={() => void save({ provider: CLAUDE_CODE, model: here ? model : c.claudeModel, key: '' })}>
              Use
            </button>
          )}
        </Setting>
        {PLANS.map((p) => (
          <Setting
            key={p.id}
            icon={<Logo id={p.id} name={p.name} />}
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
                <InUse on={inUse(p.id)} />
                {!inUse(p.id) && (
                  <button className="btn" disabled={busy || !!signing} onClick={() => void save({ provider: p.id, model: '', key: '' })}>
                    Use
                  </button>
                )}
                <Act icon={LogOut} name="Sign out" onClick={() => forget(p.id)} />
              </>
            ) : (
              <button className="btn" disabled={!!signing || busy} onClick={() => void signIn(p.id)}>
                <LogIn size={14} />
                Sign in
              </button>
            )}
          </Setting>
        ))}
        <Setting
          icon={<Logo id="google-ai-ultra" name="Google" />}
          title="Google AI Ultra"
          help={
            signedIn('google-ai-ultra') ? (
              'Google asks you to sign in again every 7 days, and may review what you send on this plan.'
            ) : (
              <>
                Google only allows this sign-in from pi itself. Run <code>pi auth login google-ai-ultra</code> in a terminal, then check again.
              </>
            )
          }
        >
          {signedIn('google-ai-ultra') ? (
            <>
              <InUse on={inUse('google-ai-ultra')} />
                {!inUse('google-ai-ultra') && (
                  <button className="btn" disabled={busy || !!signing} onClick={() => void save({ provider: 'google-ai-ultra', model: '', key: '' })}>
                    Use
                  </button>
                )}
              <Act icon={LogOut} name="Sign out" onClick={() => forget('google-ai-ultra')} />
            </>
          ) : (
            <button className="btn" onClick={() => void tota.attempt(tota.refreshPi)}>
              Check again
            </button>
          )}
        </Setting>
      </div>

      <Head icon={KeyRound} tone="amber">Pay per use</Head>
      <div className="panel">
        <Setting
          icon={<Logo id="anthropic" name="Claude" />}
          title="Claude API"
          help={
            signedIn('anthropic') ? (
              <>
                Signed in through pi. According to pi, Anthropic bills this as{' '}
                <button className="link" onClick={() => openLink('https://claude.ai/settings/usage')}>
                  extra usage
                </button>
                , per token, and not from your plan’s limits.
              </>
            ) : claudeKey ? (
              'Uses your API key. You pay per use in the Claude Console.'
            ) : (
              <>
                Use a key from the{' '}
                <button className="link" onClick={() => openLink('https://platform.claude.com/settings/keys')}>
                  Claude Console
                </button>
                . For a Claude plan, use Claude Code above.
              </>
            )
          }
        >
          {signedIn('anthropic') || claudeKey ? (
            <>
              <InUse on={inUse('anthropic')} otherwise={signedIn('anthropic') ? 'Signed in' : 'Key saved'} />
              {!inUse('anthropic') && (
                <button className="btn" disabled={busy || !!signing} onClick={() => void save({ provider: 'anthropic', model: '', key: '' })}>
                  Use
                </button>
              )}
              {signedIn('anthropic') && (
                <Act icon={LogOut} name="Sign out" onClick={() => forget('anthropic')} />
              )}
            </>
          ) : (
            <button className="btn primary" disabled={busy || !!signing} onClick={addClaudeKey}>
              <KeyRound size={14} />
              Add API key
            </button>
          )}
        </Setting>
      </div>

      <Head icon={Cpu} tone="violet">Model</Head>
      <div className="panel">
        <Setting icon={Cloud} tone="blue" title="Provider">
          <Picker
            below
            label="Provider"
            value={provider}
            options={providers.map((p) => ({
              value: p,
              label: label(p),
              icon: p === CLAUDE_CODE ? <Terminal size={14} /> : <Logo id={p} name={label(p)} size={16} />,
              note: p === CLAUDE_CODE || pi.recommended[p] || pi.models.some((m) => m.provider === p) ? undefined : 'Not set up',
            }))}
            onChange={choose}
          />
        </Setting>
        {!isPlan && (
          <Setting
            icon={KeyRound}
            tone="amber"
            title="API key"
            help={signedIn(provider) ? 'Signed in through pi in your terminal. A key entered here replaces that.' : hasKey ? 'A key is saved. Enter a new one to replace it.' : 'Saved in pi’s own auth file, readable only by you.'}
          >
            <input ref={keyField} className="field" type="password" aria-label="API key" autoComplete="off" placeholder={hasKey ? '••••••••' : 'Paste key'} value={key} onChange={(e) => setKey(e.target.value)} />
          </Setting>
        )}
        <Setting icon={Cpu} tone="violet" title="Model" more={here ? undefined : model || mustPick ? undefined : best ? 'Picks pi’s recommended model, and moves to newer ones as pi updates.' : 'Chosen for you once this provider is set up.'}>
          <Picker
            label="Model"
            value={model}
            empty={{ label: model }}
            options={[
              { value: '', label: here ? 'Claude Code’s own choice' : mustPick ? 'Choose a model' : 'Automatic', note: best },
              ...(here ? CLAUDE_MODELS.map((m) => ({ value: m, label: modelName(m) })) : models.map((m) => ({ value: m.model, label: m.model }))),
            ]}
            onChange={setModel}
          />
        </Setting>
        <Setting icon={Brain} tone="coral" title="Thinking" more="More thinking is slower and costs more.">
          <Picker
            label="Thinking"
            value={thinking}
            empty={{ label: thinking }}
            options={here ? [{ value: '', label: 'Automatic' }, ...THINKING.slice(2).map((t) => ({ value: t, label: t }))] : THINKING.map((t) => ({ value: t, label: t }))}
            onChange={setThinking}
          />
        </Setting>
        <div className="panel-foot">
          <span className={test ? (test.ok ? 'plus' : 'minus') : 'dim'}>
            {test && (test.ok ? <Check size={14} /> : <X size={14} />)}
            {test?.message ?? (here ? '' : `pi ${pi.version}`)}
          </span>
          <button className="btn primary" disabled={busy || !!signing || !provider || (mustPick && !model) || (here ? !pi.claudeCode.signedIn : isPlan && !signedIn(provider))} onClick={() => void save()}>
            {busy ? 'Testing…' : 'Save and test'}
          </button>
        </div>
      </div>
      {!here && <p className="foot-note">These settings are shared with pi in your terminal.</p>}
    </>
  );
}
