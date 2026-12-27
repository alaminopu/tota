import React, { useState } from 'react';
import { ExternalLink, Link2 } from 'lucide-react';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { baseName } from '../lib/format';
import { SlackIdentity } from './Automation';
import Logo from './Logo';
import { openLink, SavedInput, Setting, Toggle, radio, radioKeys } from './ui';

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

export function JiraSource({ tota }: { tota: Tota }) {
  const c = tota.config!;
  const [form, setForm] = useState({ site: '', email: '', token: '' });
  const [busy, setBusy] = useState(false);
  const saved = tota.secrets.jira;
  const feed = tota.inbox?.jira;
  const [changing, setChanging] = useState(false);
  const save = async (value: string) => {
    setBusy(true);
    const ok = await tota.attempt(async () => tota.setSecrets(await api.saveSecret('jira', value)), value ? 'Jira is connected' : 'Jira is disconnected');
    if (ok) {
      setForm({ site: '', email: '', token: '' });
      setChanging(false);
      void tota.refreshInbox().catch(() => {});
      void api.refreshDesk().catch(() => {});
    }
    setBusy(false);
  };
  const field = (key: keyof typeof form, label: string, placeholder: string, type = 'text') => (
    <label>
      {label}
      <input className="field" type={type} autoComplete="off" spellCheck={false} placeholder={placeholder} value={form[key]} onChange={(e) => setForm({ ...form, [key]: e.target.value })} />
    </label>
  );
  if (saved && !changing) {
    return (
      <div className="panel">
        <Setting title="Status">
          <span className={feed?.error ? 'minus' : 'plus'}>{tota.inboxLoading ? 'Checking…' : feed?.error ?? `Connected${feed?.account ? ` to ${feed.account}` : ''}`}</span>
          <button className="btn" disabled={busy} onClick={() => setChanging(true)}>
            Change token
          </button>
          <button className="btn" disabled={busy} onClick={() => void save('')}>
            Disconnect
          </button>
        </Setting>
        <Setting title="Projects" help="Their keys, for project inboxes and routines. If it is one, new issues go there. Leave empty for all projects.">
          <SavedInput aria-label="Jira project keys" placeholder="ENG, SHOP" value={c.jiraProject ?? ''} onSave={async (jiraProject) => void ((await tota.updateConfig({ jiraProject })) && (await tota.refreshInbox()))} />
        </Setting>
      </div>
    );
  }
  return (
    <div className="connect">
      <div className="connect-steps">
        <ol>
          <li><span>Open your Atlassian account’s API tokens and click <b>Create API token</b>.</span></li>
          <li><span>Choose how long it lasts, up to a year, and copy it.</span></li>
          <li><span>Paste it here, with your Jira address and the email address of that account.</span></li>
        </ol>
        <button className="btn" onClick={() => openLink('https://id.atlassian.com/manage-profile/security/api-tokens')}>
          Open API tokens
          <ExternalLink size={13} />
        </button>
        <p>For a token with scopes, choose <b>read:jira-work</b> and <b>write:jira-work</b>. Jira Cloud only.</p>
      </div>
      <form
        className="connect-form jira-form"
        onSubmit={(e) => {
          e.preventDefault();
          void save(JSON.stringify(form));
        }}
      >
        {field('site', 'Jira address', 'acme.atlassian.net')}
        {field('email', 'Email', 'you@acme.com', 'email')}
        {field('token', 'API token', 'ATATT…', 'password')}
        <div>
          {changing && (
            <button type="button" className="btn" disabled={busy} onClick={() => setChanging(false)}>
              Cancel
            </button>
          )}
          <button className="btn primary" disabled={busy || !form.site.trim() || !form.email.trim() || !form.token.trim()}>
            {busy ? 'Checking…' : 'Connect'}
          </button>
        </div>
        <p>Tota reads issues, and writes only what you send or let it send. The token stays on this computer, and the agent never sees it.</p>
      </form>
    </div>
  );
}

const CALENDARS: { id: string; name: string; open?: string; steps: React.ReactNode[]; note?: string }[] = [
  {
    id: 'googlecalendar',
    name: 'Google',
    open: 'https://calendar.google.com/calendar/r/settings',
    steps: [<>In the settings, click your calendar’s name on the left.</>, <>Click <b>Integrate calendar</b>.</>, <>Copy the <b>Secret address in iCal format</b>.</>],
    note: 'Not there? On a work or school account, an administrator may have turned it off.',
  },
  {
    id: 'microsoftoutlook',
    name: 'Outlook',
    open: 'https://outlook.live.com/calendar/',
    steps: [<>In the settings, open <b>Calendar</b>, then <b>Shared calendars</b>.</>, <>Under <b>Publish a calendar</b>, choose yours with all details and publish it.</>, <>Copy the <b>ICS</b> link.</>],
    note: 'On a work or school account, an administrator may have turned this off.',
  },
  {
    id: 'icloud',
    name: 'iCloud',
    open: 'https://www.icloud.com/calendar',
    steps: [<>Click the share button next to your calendar’s name.</>, <>Turn on <b>Public Calendar</b>.</>, <>Copy the link.</>],
  },
  {
    id: 'protoncalendar',
    name: 'Proton',
    open: 'https://calendar.proton.me/',
    steps: [<>Open the settings of your calendar and find <b>Share with anyone</b>.</>, <>Click <b>Create link</b> and choose <b>Full view</b>. With Limited view, Tota can’t see what your meetings are.</>, <>Copy the link.</>],
    note: 'Needs a paid Proton plan. With Full view, Proton’s servers can read this calendar when the link is used.',
  },
  { id: 'other', name: 'Other', steps: [<>Look for a way to share, publish or export your calendar as a link.</>, <>Copy the iCal or ICS address. It often ends in <b>.ics</b>.</>] },
];

export function CalendarSource({ tota }: { tota: Tota }) {
  const [link, setLink] = useState('');
  const [busy, setBusy] = useState(false);
  const [picked, setPicked] = useState(CALENDARS[0].id);
  const [changing, setChanging] = useState(false);
  const from = CALENDARS.find((c) => c.id === picked)!;
  const save = async (value: string) => {
    setBusy(true);
    const ok = await tota.attempt(async () => tota.setSecrets(await api.saveSecret('calendar', value)), value ? 'Calendar connected' : 'Calendar disconnected');
    if (ok) {
      setLink('');
      setChanging(false);
    }
    setBusy(false);
  };
  if (tota.secrets.calendar && !changing) {
    return (
      <div className="connected">
        <span>Your meetings show on Today. Tota only reads them.</span>
        <button className="btn" disabled={busy} onClick={() => setChanging(true)}>
          Use another calendar
        </button>
        <button className="btn" disabled={busy} onClick={() => void save('')}>
          Disconnect
        </button>
      </div>
    );
  }
  return (
    <div className="connect">
      <div className="providers" role="radiogroup" aria-label="Your calendar" onKeyDown={radioKeys}>
        {CALENDARS.map((c) => (
          <button key={c.id} {...radio(c.id === picked)} onClick={() => setPicked(c.id)}>
            {c.id === 'other' ? <span className="logo other"><Link2 size={15} /></span> : <Logo id={c.id} name={c.name} size={28} />}
            {c.name}
          </button>
        ))}
      </div>
      <div className="connect-steps" key={from.id}>
        <ol>
          {from.steps.map((s, i) => (
            <li key={i}>
              <span>{s}</span>
            </li>
          ))}
        </ol>
        {from.open && (
          <button className="btn" onClick={() => openLink(from.open!)}>
            Open {from.name} Calendar
            <ExternalLink size={13} />
          </button>
        )}
        {from.note && <p>{from.note}</p>}
      </div>
      <form
        className="connect-form"
        onSubmit={(e) => {
          e.preventDefault();
          void save(link.trim());
        }}
      >
        <label htmlFor="calendar-link">Paste the link here</label>
        <div>
          <input id="calendar-link" className="field" type="password" autoComplete="off" placeholder="https://" value={link} onChange={(e) => setLink(e.target.value)} />
          {changing && (
            <button type="button" className="btn" disabled={busy} onClick={() => { setLink(''); setChanging(false); }}>
              Cancel
            </button>
          )}
          <button className="btn primary" disabled={busy || !link.trim()}>
            {busy ? 'Checking…' : 'Connect'}
          </button>
        </div>
        <p>Tota only reads your calendar. The link works like a password, so it is saved as one and stays on this computer.</p>
      </form>
    </div>
  );
}

export function SentrySource({ tota }: { tota: Tota }) {
  const [form, setForm] = useState({ host: 'sentry.io', org: '', token: '' });
  const [busy, setBusy] = useState(false);
  const [changing, setChanging] = useState(false);
  const feed = tota.inbox?.sentry;
  const save = async (value: string) => {
    setBusy(true);
    const ok = await tota.attempt(async () => tota.setSecrets(await api.saveSecret('sentry', value)), value ? 'Sentry is connected' : 'Sentry is disconnected');
    if (ok) {
      setForm({ host: 'sentry.io', org: '', token: '' });
      setChanging(false);
      void tota.refreshInbox().catch(() => {});
      void api.refreshDesk().catch(() => {});
    }
    setBusy(false);
  };
  if (tota.secrets.sentry && !changing) {
    return (
      <div className="panel">
        <Setting title="Status" help={tota.config!.recentWorkspaces.length > 1 ? 'Say which Sentry projects belong to a project in that project’s settings.' : undefined}>
          <span className={feed?.error ? 'minus' : 'plus'}>{tota.inboxLoading ? 'Checking…' : feed?.error ?? `Connected${feed?.account ? ` to ${feed.account}` : ''}`}</span>
          <button className="btn" disabled={busy} onClick={() => setChanging(true)}>
            Change token
          </button>
          <button className="btn" disabled={busy} onClick={() => void save('')}>
            Disconnect
          </button>
        </Setting>
      </div>
    );
  }
  const host = form.host.trim().replace(/^https?:\/\//, '').split('/')[0] || 'sentry.io';
  const field = (key: keyof typeof form, label: string, placeholder: string, type = 'text') => (
    <label>
      {label}
      <input className="field" type={type} autoComplete="off" spellCheck={false} placeholder={placeholder} value={form[key]} onChange={(e) => setForm({ ...form, [key]: e.target.value })} />
    </label>
  );
  return (
    <div className="connect">
      <div className="connect-steps">
        <ol>
          <li><span>Open your personal tokens in Sentry and click <b>Create New Token</b>.</span></li>
          <li><span>Choose <b>Read</b> for Organization, and <b>Read &amp; Write</b> for Issue &amp; Event.</span></li>
          <li><span>Create it, copy it and paste it here.</span></li>
        </ol>
        <button className="btn" onClick={() => openLink(`https://${host}/settings/account/api/auth-tokens/`)}>
          Open personal tokens
          <ExternalLink size={13} />
        </button>
        <p>For a Sentry of your own, enter its address first.</p>
      </div>
      <form
        className="connect-form jira-form"
        onSubmit={(e) => {
          e.preventDefault();
          void save(JSON.stringify(form));
        }}
      >
        {field('host', 'Sentry address', 'sentry.io')}
        {field('org', 'Organization, if you have several', 'acme')}
        {field('token', 'Personal token', 'sntryu_…', 'password')}
        <div>
          {changing && (
            <button type="button" className="btn" disabled={busy} onClick={() => setChanging(false)}>
              Cancel
            </button>
          )}
          <button className="btn primary" disabled={busy || !form.token.trim()}>
            {busy ? 'Checking…' : 'Connect'}
          </button>
        </div>
        <p>The agent gets an error’s stack trace, but not who it happened to, what they sent or the values of variables. The token stays on this computer.</p>
      </form>
    </div>
  );
}

export function GitlabSource({ tota }: { tota: Tota }) {
  const [form, setForm] = useState({ host: 'gitlab.com', token: '' });
  const [busy, setBusy] = useState(false);
  const [changing, setChanging] = useState(false);
  const feed = tota.inbox?.gitlab;
  const save = async (value: string) => {
    setBusy(true);
    const ok = await tota.attempt(async () => tota.setSecrets(await api.saveSecret('gitlab', value)), value ? 'GitLab is connected' : 'GitLab is disconnected');
    if (ok) {
      setForm({ host: 'gitlab.com', token: '' });
      setChanging(false);
      void tota.refreshInbox().catch(() => {});
      void api.refreshDesk().catch(() => {});
    }
    setBusy(false);
  };
  if (tota.secrets.gitlab && !changing) {
    return (
      <div className="panel">
        <Setting title="Status">
          <span className={feed?.error ? 'minus' : 'plus'}>{tota.inboxLoading ? 'Checking…' : feed?.error ?? `Connected${feed?.account ? ` as ${feed.account}` : ''}`}</span>
          <button className="btn" disabled={busy} onClick={() => setChanging(true)}>
            Change token
          </button>
          <button className="btn" disabled={busy} onClick={() => void save('')}>
            Disconnect
          </button>
        </Setting>
        <Setting title="Open merge requests as drafts">
          <Toggle on={tota.config!.githubDraftDefault} label="Open as drafts" onChange={(v) => void tota.updateConfig({ githubDraftDefault: v })} />
        </Setting>
      </div>
    );
  }
  const host = form.host.trim().replace(/^https?:\/\//, '').split('/')[0] || 'gitlab.com';
  return (
    <div className="connect">
      <div className="connect-steps">
        <ol>
          <li><span>Open your access tokens on GitLab. The name and the <b>api</b> scope are filled in.</span></li>
          <li><span>Choose how long it lasts, create it and copy it.</span></li>
          <li><span>Paste it here.</span></li>
        </ol>
        <button className="btn" onClick={() => openLink(`https://${host}/-/user_settings/personal_access_tokens?name=Tota&scopes=api`)}>
          Open access tokens
          <ExternalLink size={13} />
        </button>
        <p>For a GitLab of your own, enter its address first.</p>
      </div>
      <form
        className="connect-form jira-form"
        onSubmit={(e) => {
          e.preventDefault();
          void save(JSON.stringify(form));
        }}
      >
        <label>
          GitLab address
          <input className="field" autoComplete="off" spellCheck={false} placeholder="gitlab.com" value={form.host} onChange={(e) => setForm({ ...form, host: e.target.value })} />
        </label>
        <label>
          Access token
          <input className="field" type="password" autoComplete="off" placeholder="glpat-…" value={form.token} onChange={(e) => setForm({ ...form, token: e.target.value })} />
        </label>
        <div>
          {changing && (
            <button type="button" className="btn" disabled={busy} onClick={() => setChanging(false)}>
              Cancel
            </button>
          )}
          <button className="btn primary" disabled={busy || !form.token.trim()}>
            {busy ? 'Checking…' : 'Connect'}
          </button>
        </div>
        <p>Projects whose <code>origin</code> is on this GitLab then work like those on GitHub. Pushing still uses your own git login. The token stays on this computer, and the agent never sees it.</p>
      </form>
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
