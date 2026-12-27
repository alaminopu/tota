import React, { useState } from 'react';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { baseName } from '../lib/format';
import { SlackIdentity } from './Automation';
import { openLink, SavedInput, Setting, Toggle } from './ui';

export function ServiceSource({ tota, kind }: { tota: Tota; kind: 'slack' | 'linear' }) {
  const c = tota.config!;
  const [token, setToken] = useState('');
  const [busy, setBusy] = useState(false);
  const name = kind === 'slack' ? 'Slack' : 'Linear';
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
    <div className="panel">
      <Setting title="Status">
        <span className={feed?.error ? 'minus' : feed?.configured ? 'plus' : 'dim'}>{status}</span>
      </Setting>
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
      {kind === 'slack' && saved && <SlackIdentity tota={tota} />}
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
  );
}

const LINKS = [
  ['Google', 'Calendar settings, your calendar, Integrate calendar, then “Secret address in iCal format”'],
  ['Outlook', 'Settings, Calendar, Shared calendars, Publish a calendar, then the ICS link'],
  ['iCloud', 'Share the calendar in the Calendar app, turn on Public Calendar, then copy the link'],
];

export function CalendarSource({ tota }: { tota: Tota }) {
  const [link, setLink] = useState('');
  const [busy, setBusy] = useState(false);
  const saved = tota.secrets.calendar;
  const save = async (value: string) => {
    setBusy(true);
    const ok = await tota.attempt(async () => tota.setSecrets(await api.saveSecret('calendar', value)), value ? 'Calendar connected' : 'Calendar disconnected');
    if (ok) setLink('');
    setBusy(false);
  };
  return (
    <div className="panel">
      <Setting
        title="Private calendar link"
        help={
          <>
            Tota only reads it. Anyone with this link can see your calendar, so it is stored like a password.
            <ul className="where">
              {LINKS.map(([name, where]) => (
                <li key={name}>
                  <strong>{name}:</strong> {where}
                </li>
              ))}
            </ul>
          </>
        }
      >
        <form
          className="inline-form"
          onSubmit={(e) => {
            e.preventDefault();
            void save(link.trim());
          }}
        >
          <input className="field" type="password" autoComplete="off" aria-label="Calendar link" placeholder={saved ? '••••••••' : 'https://…/basic.ics'} value={link} onChange={(e) => setLink(e.target.value)} />
          <button className="btn primary" disabled={busy || !link.trim()}>
            {busy ? 'Checking…' : 'Save'}
          </button>
          {saved && (
            <button type="button" className="btn" disabled={busy} onClick={() => void save('')}>
              Disconnect
            </button>
          )}
        </form>
      </Setting>
    </div>
  );
}

export function GithubSource({ tota }: { tota: Tota }) {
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
