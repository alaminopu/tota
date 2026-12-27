import React, { useEffect, useRef, useState } from 'react';
import {
  CalendarDays, ChevronRight, CircleCheck, CircleDashed, Eye, Inbox, KeyRound, LogIn, Pencil, Plug, Plus, RefreshCw, ShieldQuestion, Trash2, TriangleAlert, Wrench,
} from 'lucide-react';
import type { Integration } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { CATALOG, type Preset } from '../lib/catalog';
import { linkOf, SERVICE_NAMES, serviceOf, toolsOnly } from '../lib/connect';
import { plural } from '../lib/format';
import { CalendarSource, GithubSource, GitlabSource, JiraSource, LinearSource, SentrySource, SlackSource } from './InboxSources';
import Logo from './Logo';
import { Act, Bit, Bits, Head, Hint } from './marks';
import { Menu, openLink, Reveal, still, Toggle } from './ui';

export type InboxSource = 'slack' | 'linear' | 'jira' | 'github' | 'gitlab' | 'sentry' | 'calendar';
type InboxFeed = Exclude<InboxSource, 'calendar'>;
type Draft = { preset?: Preset; edit?: Integration };

export default function IntegrationsView({ tota, source, onSource }: { tota: Tota; source: InboxSource | null; onSource: (s: InboxSource | null) => void }) {
  const [draft, setDraft] = useState<Draft | null>(null);
  const [signing, setSigning] = useState<string[]>([]);
  // Coming here for one inbox source: show it, since it sits below everything else.
  const wanted = useRef(source);
  useEffect(() => {
    const frame = requestAnimationFrame(() => wanted.current && document.getElementById(`source-${wanted.current}`)?.scrollIntoView({ block: 'start' }));
    return () => cancelAnimationFrame(frame);
  }, []);
  const all = tota.integrations;
  const left = CATALOG.filter((p) => !all.some((s) => s.preset === p.id));

  const signIn = async (s: { id: string; name: string }) => {
    setSigning((x) => [...x, s.id]);
    await tota.attempt(() => api.signInIntegration(s.id), `${s.name} is connected`);
    setSigning((x) => x.filter((id) => id !== s.id));
  };

  const show = (id: InboxSource) => {
    onSource(id);
    requestAnimationFrame(() => document.getElementById(`source-${id}`)?.scrollIntoView({ block: 'start', behavior: still() ? 'instant' : 'smooth' }));
  };
  /** Someone who added a service's tools may well expect that to be all. */
  const also = (preset: string) => {
    const service = serviceOf(preset);
    return service && linkOf(service, tota) === 'tools' ? () => show(service) : undefined;
  };

  const add = (p: Preset) => {
    // One connection gives tasks Slack's tools and fills the inbox.
    if (p.id === 'slack') {
      if (tota.secrets.slackAs === 'user') return void tota.attempt(api.addSlackTools);
      setDraft(null);
      return show('slack');
    }
    if (p.token || p.env) return setDraft({ preset: p });
    setDraft(null);
    void tota.attempt(async () => {
      const s = await api.saveIntegration({ id: '', name: p.name, preset: p.id, url: p.url ?? '', command: '', enabled: true });
      void signIn(s);
    });
  };

  return (
    <section className="settings">
      <header className="page-head">
        <div>
          <h1>Integrations</h1>
          <p>Connect the services your tasks need to look things up and act on them.</p>
        </div>
        {!(draft && !draft.edit && !draft.preset) && (
          <button className="btn" onClick={() => setDraft({})}>
            <Plus size={14} />
            Add your own
          </button>
        )}
      </header>

      {draft && !draft.edit && <Form key={draft.preset?.id ?? 'own'} draft={draft} tota={tota} onClose={() => setDraft(null)} />}

      {all.length > 0 && (
        <>
          <Head icon={Wrench} tone="blue">
            Tools for your tasks
            <Hint about="tools for your tasks">Tasks can look things up freely. Anything that makes a change asks you first, and Review and Ask tasks can’t make changes at all. Your sign-ins stay in Tota: the agent sees results, never tokens.</Hint>
          </Head>
          <div className="panel">
            {all.map((s) =>
              draft?.edit?.id === s.id ? (
                <Form key={s.id} draft={draft} tota={tota} onClose={() => setDraft(null)} />
              ) : (
                <Row key={s.id} server={s} tota={tota} signing={signing.includes(s.id)} onSignIn={() => void signIn(s)} onEdit={() => setDraft({ edit: s })} onAlso={also(s.preset)} />
              ),
            )}
          </div>
        </>
      )}

      {left.length > 0 && (
        <>
          <Head icon={Plus} tone="sage">{all.length ? 'Add more' : 'Pick one to start'}</Head>
          <div className="catalog">
            {left.map((p) => (
              <button key={p.id} className="catalog-item" onClick={() => add(p)}>
                <Logo id={p.id} name={p.name} />
                <span className="catalog-text">
                  <span className="setting-title">{p.name}</span>
                  <span className="setting-help">{p.about}</span>
                </span>
                <Plus size={14} />
              </button>
            ))}
          </div>
        </>
      )}

      <Head icon={Inbox} tone="amber">
        Your day, inbox and routines
        <Hint about="these connections">These fill your Today screen and inbox, and start routines. Slack’s connection also gives tasks its tools. The others are set up separately from the tools above.</Hint>
      </Head>
      <div className="panel">
        {(['github', 'gitlab', 'linear', 'jira', 'sentry', 'slack', 'calendar'] as const).map((id) => {
          const feed = id === 'calendar' ? { error: null } : tota.inbox?.[id];
          const link = id === 'calendar' ? (tota.secrets.calendar ? 'on' : 'off') : linkOf(id, tota);
          const open = source === id;
          return (
            <div key={id} id={`source-${id}`} className="source">
              <button className="source-head" aria-expanded={open} onClick={() => onSource(open ? null : id)}>
                <ChevronRight size={14} className={`chev ${open ? 'open' : ''}`} />
                {id === 'calendar' ? <span className="logo calendar"><CalendarDays size={14} /></span> : <Logo id={id} name={id} size={24} />}
                <span className="setting-title">{id === 'calendar' ? 'Calendar' : SERVICE_NAMES[id]}</span>
                {link === 'on' && feed?.error ? <Bit icon={TriangleAlert} tone="coral" name="Problem">Problem</Bit> : link === 'on' ? <Bit icon={CircleCheck} tone="sage" name="Connected" /> : link === 'checking' ? <Bit icon={CircleDashed} name="Checking…" /> : link === 'tools' ? <Bit icon={Wrench} tone="amber" name={toolsOnly(id as InboxFeed)}>Tools only</Bit> : <Bit icon={Plug} tone="blue" name="Not connected">Connect</Bit>}
              </button>
              <Reveal open={open}>
                <div className="source-body">{link === 'tools' && <p className="tools-only">{toolsOnly(id as InboxFeed)}</p>}{id === 'github' ? <GithubSource tota={tota} /> : id === 'calendar' ? <CalendarSource tota={tota} /> : id === 'sentry' ? <SentrySource tota={tota} /> : id === 'gitlab' ? <GitlabSource tota={tota} /> : id === 'jira' ? <JiraSource tota={tota} /> : id === 'slack' ? <SlackSource tota={tota} /> : <LinearSource tota={tota} />}</div>
              </Reveal>
            </div>
          );
        })}
      </div>
    </section>
  );
}

function Row({ server: s, tota, signing, onSignIn, onEdit, onAlso }: { server: Integration; tota: Tota; signing: boolean; onSignIn: () => void; onEdit: () => void; /** Set when only its tools are connected. */ onAlso?: () => void }) {
  const [open, setOpen] = useState(false);
  const { id, name, preset, url, command } = s;
  const connect = () => void tota.attempt(() => api.connectIntegration(id));
  const usesSignIn = !!url && !s.hasToken;
  const reads = s.tools.filter((t) => t.readOnly).length;
  const status = signing
    ? 'Finish signing in in your browser…'
    : !s.enabled
      ? 'Off'
      : s.status === 'connected'
        ? `${plural(s.tools.length, 'tool')}, ${reads} read-only`
        : s.status === 'connecting'
          ? 'Connecting…'
          : s.status === 'signin'
            ? s.hasToken ? 'The token was not accepted' : 'Needs you to sign in'
            : s.error ?? 'Not connected';
  const counts = [plural(s.tools.length, 'tool'), reads > 0 && `${reads} read-only`, s.tools.length > reads && `${s.tools.length - reads} ask first`].filter(Boolean).join(', ');
  const bad = !signing && s.enabled && (s.status === 'error' || s.status === 'signin');

  return (
    <div className="source">
      <div className="integration">
        <Logo id={preset} name={name} />
        <div className="setting-text">
          <div className="setting-title">{name}</div>
          {s.enabled && s.status === 'connected' && !signing ? (
            <button className="setting-help link-btn" aria-expanded={open} aria-label={counts} onClick={() => setOpen(!open)}>
              <Bits>
                <Bit icon={Wrench} name={status}>{plural(s.tools.length, 'tool')}</Bit>
                {reads > 0 && <Bit icon={Eye} tone="sage" name={`${reads} read-only`}>{reads}</Bit>}
                {s.tools.length > reads && <Bit icon={ShieldQuestion} tone="amber" name={`${s.tools.length - reads} ask first`}>{s.tools.length - reads}</Bit>}
              </Bits>
              <ChevronRight size={11} className={`chev ${open ? 'open' : ''}`} />
            </button>
          ) : (
            <div className={`setting-help ${bad ? 'minus' : ''}`}>{status}</div>
          )}
        </div>
        {signing ? (
          <button className="btn" onClick={() => void api.cancelIntegrationSignIn(id)}>
            Cancel
          </button>
        ) : (
          <>
            {onAlso && !bad && (
              <button className="btn" onClick={onAlso}>
                <Inbox size={14} />
                Use in Today and routines
              </button>
            )}
            {s.enabled && s.status === 'signin' && (
              <button className="btn primary" onClick={usesSignIn ? onSignIn : onEdit}>
                {usesSignIn ? <LogIn size={14} /> : <KeyRound size={14} />}
                {usesSignIn ? 'Sign in' : 'Change token'}
              </button>
            )}
            {s.enabled && (s.status === 'error' || s.status === 'off') && (
              <Act icon={RefreshCw} name="Try again" onClick={connect} />
            )}
            <Toggle
              on={s.enabled}
              label={`Use ${name}`}
              onChange={(enabled) =>
                void tota.attempt(async () => {
                  await api.saveIntegration({ id, name, preset, url, command, enabled });
                  // The row itself shows a failed connection.
                  if (enabled) void api.connectIntegration(id).catch(() => {});
                })
              }
            />
            <Menu
              label={`More for ${name}`}
              items={[
                { label: 'Reconnect', icon: <RefreshCw size={14} />, run: connect },
                ...(usesSignIn ? [{ label: 'Sign in again', icon: <KeyRound size={14} />, run: onSignIn }] : []),
                { label: 'Edit', icon: <Pencil size={14} />, run: onEdit },
                { label: 'Remove', icon: <Trash2 size={14} />, danger: true, confirm: 'Remove and forget sign-in?', run: () => void tota.attempt(() => api.removeIntegration(id), `${name} removed`) },
              ]}
            />
          </>
        )}
      </div>
      <Reveal open={open && s.status === 'connected'}>
        <ul className="tool-list">
          {s.tools.map((t) => (
            <li key={t.name} title={t.description}>
              <code>{t.name}</code>
              <span>{t.description.split('\n')[0]}</span>
              {!t.readOnly && <Bit icon={ShieldQuestion} tone="amber" name="Asks first" />}
            </li>
          ))}
        </ul>
      </Reveal>
    </div>
  );
}

/** Add or change a server that needs more than one click. */
function Form({ draft, tota, onClose }: { draft: Draft; tota: Tota; onClose: () => void }) {
  const { edit } = draft;
  const preset = draft.preset ?? CATALOG.find((p) => p.id === edit?.preset);
  const [name, setName] = useState(edit?.name ?? preset?.name ?? '');
  const [where, setWhere] = useState(edit ? edit.url || edit.command : preset?.url ?? preset?.command ?? '');
  const [token, setToken] = useState('');
  const [env, setEnv] = useState<Record<string, string>>({});
  const [envText, setEnvText] = useState('');
  const [busy, setBusy] = useState(false);
  const box = useRef<HTMLFormElement>(null);
  // The card that opened this may be far below it.
  useEffect(() => box.current?.scrollIntoView({ block: 'nearest', behavior: still() ? 'instant' : 'smooth' }), []);
  const local = !!where.trim() && !/^https?:\/\//i.test(where.trim());
  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === 'Escape' && onClose();
    window.addEventListener('keydown', esc);
    return () => window.removeEventListener('keydown', esc);
  }, [onClose]);

  const fields = preset?.env ?? [];
  const typed = Object.fromEntries(
    envText.split('\n').filter((l) => l.includes('=')).map((l) => [l.slice(0, l.indexOf('=')).trim(), l.slice(l.indexOf('=') + 1).trim()]),
  );
  const secrets = local ? { env: preset ? env : typed } : { token };
  const given = local ? Object.values(secrets.env ?? {}).some((v) => v.trim()) : !!token.trim();
  const filled = fields.filter((f) => env[f.name]?.trim()).length;
  // When editing, leave everything empty to keep what is saved, or fill in all of it.
  const complete = edit ? filled === 0 || filled === fields.length : filled === fields.length && (!preset?.token || !!token.trim());
  const ready = !!name.trim() && !!where.trim() && complete;

  const save = async () => {
    setBusy(true);
    const ok = await tota.attempt(async () => {
      const at = where.trim();
      const s = await api.saveIntegration(
        { id: edit?.id ?? '', name, preset: preset?.id ?? '', url: local ? '' : at, command: local ? at : '', enabled: true },
        given ? secrets : undefined,
      );
      void api.connectIntegration(s.id).catch(() => {});
    });
    setBusy(false);
    if (ok) onClose();
  };

  return (
    <form
      ref={box}
      className="form"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      {!preset && (
        <div className="form-row">
          <label>
            Name
            <input className="field" autoFocus value={name} onChange={(e) => setName(e.target.value)} placeholder="Internal docs" />
          </label>
          <label className="wide">
            Web address or command
            <input className="field mono" value={where} onChange={(e) => setWhere(e.target.value)} placeholder="https://example.com/mcp or npx -y some-mcp-server" />
          </label>
        </div>
      )}
      {preset && (
        <div className="form-title">
          <Logo id={preset.id} name={preset.name} />
          <span className="setting-title">{edit ? `Change ${preset.name}` : `Connect ${preset.name}`}</span>
        </div>
      )}
      {preset?.token && (
        <p className="setting-help">
          {preset.token.help}{' '}
          <button type="button" className="link" onClick={() => openLink(preset.token!.link)}>
            Open the page
          </button>
        </p>
      )}
      {!local && (!preset || preset.token) && (
        <label>
          {preset?.token?.label ?? 'Access token (leave empty to sign in with your browser)'}
          <input className="field" type="password" autoComplete="off" autoFocus={!!preset} value={token} onChange={(e) => setToken(e.target.value)} placeholder={edit?.hasToken ? 'Leave empty to keep the saved one' : ''} />
        </label>
      )}
      {local && fields.map((f) => (
        <label key={f.name}>
          {f.label}
          <input
            className="field"
            type={f.secret ? 'password' : 'text'}
            autoComplete="off"
            value={env[f.name] ?? ''}
            onChange={(e) => setEnv({ ...env, [f.name]: e.target.value })}
            placeholder={edit?.envNames.includes(f.name) ? 'Enter all fields again to change' : ''}
          />
        </label>
      ))}
      {local && !preset && (
        <label>
          Settings for it, one NAME=value per line (optional)
          <textarea className="field mono" rows={3} value={envText} onChange={(e) => setEnvText(e.target.value)} placeholder={edit?.envNames.length ? `Saved: ${edit.envNames.join(', ')}. Enter all again to change.` : 'API_KEY=…'} />
        </label>
      )}
      <div className="form-foot">
        <span className="setting-help">{local ? 'This runs a program on your computer with your own permissions. Only add ones you trust.' : 'Only add servers you trust. Tasks send them the text of each request.'}</span>
        <span className="btns">
          <button type="button" className="btn" onClick={onClose}>
            Cancel
          </button>
          <button className="btn primary" disabled={!ready || busy}>
            {edit ? 'Save' : 'Connect'}
          </button>
        </span>
      </div>
    </form>
  );
}
