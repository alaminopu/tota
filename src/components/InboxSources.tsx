import React, { useState } from 'react';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { baseName } from '../lib/format';
import { openLink, SavedInput, Setting, Toggle } from './ui';

export function ServiceSource({ tota, kind }: { tota: Tota; kind: 'slack' | 'linear' }) {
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
