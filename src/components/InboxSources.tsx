import React, { useState } from 'react';
import { ExternalLink, Link2 } from 'lucide-react';
import type { Tota } from '../lib/useTota';
import { linkOf, type Service } from '../lib/connect';
import { api } from '../lib/api';
import { SLACK_APP_LINK } from '../lib/catalog';
import { baseName, plural } from '../lib/format';
import { SlackIdentity } from './Automation';
import Logo from './Logo';
import { openLink, SavedInput, Setting, Toggle, radio, radioKeys } from './ui';

export function LinearSource({ tota }: { tota: Tota }) {
  const [token, setToken] = useState('');
  const [busy, setBusy] = useState(false);
  const save = async (value: string) => {
    setBusy(true);
    await tota.attempt(async () => {
      tota.setSecrets(await api.saveSecret('linear', value));
      setToken('');
      await tota.refreshInbox();
    });
    setBusy(false);
  };
  return (
    <div className="panel">
      <Setting title="Status">
        <Status tota={tota} service="linear" busy={busy} />
      </Setting>
      <Setting
        title="API key"
        help={
          <>
            Create one in{' '}
            <button className="link" onClick={() => openLink('https://linear.app/settings/account/security')}>Linear’s security settings</button>.
          </>
        }
      >
        <form
          className="inline-form"
          onSubmit={(e) => {
            e.preventDefault();
            void save(token);
          }}
        >
          <input className="field" type="password" autoComplete="off" aria-label="Linear token" placeholder={tota.secrets.linear ? '••••••••' : 'lin_api_…'} value={token} onChange={(e) => setToken(e.target.value)} />
          <button className="btn primary" disabled={busy || !token.trim()}>
            Save
          </button>
          {tota.secrets.linear && (
            <button type="button" className="btn" disabled={busy} onClick={() => void save('')}>
              Disconnect
            </button>
          )}
        </form>
      </Setting>
      <Setting title="Team" help="Team key, such as ENG. Leave empty for all teams.">
        <SavedInput aria-label="Team key" placeholder="ENG" value={tota.config!.linearTeam} onSave={async (linearTeam) => void ((await tota.updateConfig({ linearTeam })) && (await tota.refreshInbox()))} />
      </Setting>
    </div>
  );
}

function Status({ tota, service, busy = false, as = 'Connected to' }: { tota: Tota; service: Service; busy?: boolean; as?: string }) {
  const on = linkOf(service, tota) === 'on';
  const feed = on ? tota.inbox?.[service] : undefined;
  const text = tota.inboxLoading || busy ? 'Checking…' : feed?.error ?? (on ? (feed?.account ? `${as} ${feed.account}` : 'Connected') : 'Not connected');
  return <span className={feed?.error ? 'minus' : on ? 'plus' : 'dim'}>{text}</span>;
}

export function SlackSource({ tota }: { tota: Tota }) {
  const [token, setToken] = useState('');
  const [busy, setBusy] = useState(false);
  const [changing, setChanging] = useState(false);
  const { slack: saved, slackAs } = tota.secrets;
  const personal = slackAs === 'user';
  const tools = tota.integrations.find((s) => s.preset === 'slack');
  const desk = tota.config!.desk;
  const show = async (change: Partial<typeof desk>) => {
    if (!(await tota.updateConfig((c) => ({ desk: { ...c.desk, ...change } })))) return;
    void tota.refreshInbox().catch(() => {});
    void api.refreshDesk().catch(() => {});
  };
  const save = async (value: string) => {
    setBusy(true);
    const ok = await tota.attempt(async () => {
      const { slackMe, ...secrets } = await api.saveSecret('slack', value);
      tota.setSecrets(secrets);
      // Who you are goes with a personal token, and with the workspace.
      if (slackMe || personal || !value) await tota.updateConfig((c) => ({ desk: { ...c.desk, slackUser: slackMe ?? '' } }));
    }, value ? 'Slack is connected' : 'Slack is disconnected');
    if (ok) {
      setToken('');
      setChanging(false);
      void tota.refreshInbox().catch(() => {});
      void api.refreshDesk().catch(() => {});
    }
    setBusy(false);
  };

  if (saved && !changing) {
    return (
      <div className="panel">
        <Setting title="Status" help={personal ? 'Tota sees Slack as you, and what you send from here is posted under your name.' : 'Connected as a bot, which only sees channels it was invited to.'}>
          <Status tota={tota} service="slack" busy={busy} />
          <button className="btn" disabled={busy} onClick={() => setChanging(true)}>
            {personal ? 'Change token' : 'Connect as yourself'}
          </button>
          <button className="btn" disabled={busy} onClick={() => void save('')}>
            Disconnect
          </button>
        </Setting>
        <Setting
          title="Slack tools for tasks"
          help={personal || tools ? 'Tasks can search and read conversations. They ask you before they post or change anything.' : 'Lets tasks search and read conversations, over MCP. Connect as yourself to get them: Slack doesn’t offer them to this bot.'}
        >
          {!tools ? (
            personal ? (
              <button className="btn" onClick={() => void tota.attempt(api.addSlackTools)}>
                Add
              </button>
            ) : (
              <span className="dim">Not available</span>
            )
          ) : tools.status === 'connected' && tools.enabled ? (
            <span className="plus">{plural(tools.tools.length, 'tool')}</span>
          ) : tools.enabled && tools.status !== 'connecting' ? (
            <>
              <span className="minus">{tools.status === 'signin' ? 'Slack did not accept the token' : tools.error ?? 'Not connected'}</span>
              <button className="btn" onClick={() => void tota.attempt(() => api.connectIntegration(tools.id))}>
                Try again
              </button>
            </>
          ) : (
            <span className="dim">{tools.enabled ? 'Connecting…' : 'Off'}</span>
          )}
        </Setting>
        {(!personal || !tota.config!.desk.slackUser) && <SlackIdentity tota={tota} />}
        <Setting
          title="Direct messages"
          help={!personal ? 'Connect as yourself to see them. A bot only sees its own.' : 'Those you have not answered yet. They never start a task by themselves.'}
        >
          {personal && <Toggle on={desk.slackDirect ?? true} label="Direct messages" onChange={(slackDirect) => void show({ slackDirect })} />}
        </Setting>
        {personal && !!tota.inbox?.slack.note && (
          <Setting title="Slack doesn’t let Tota read them yet" help={!/permission/.test(tota.inbox.slack.note) ? tota.inbox.slack.note : <>On Slack, open your Tota app, then <b>OAuth &amp; Permissions</b>. Under <b>User Token Scopes</b> add <code>im:read</code>, <code>im:history</code>, <code>mpim:read</code> and <code>mpim:history</code>, and click <b>Reinstall</b>. If Slack shows a new token, paste it with Change token.</>}>
            <button className="btn" onClick={() => openLink('https://api.slack.com/apps')}>
              Open Slack apps
              <ExternalLink size={13} />
            </button>
            <button className="btn" disabled={tota.inboxLoading} onClick={() => void tota.refreshInbox().catch(() => {})}>
              Check again
            </button>
          </Setting>
        )}
        <Setting title="Threads you wrote in" help="New replies from others since your last one">
          <Toggle on={desk.slackThreads ?? true} label="Threads you wrote in" onChange={(slackThreads) => void show({ slackThreads })} />
        </Setting>
        <Setting title="Channels to look in" help={`Channels, separated with commas. Leave empty for public channels ${personal ? 'you are in' : 'the bot has joined'}.`}>
          <SavedInput
            aria-label="Channels"
            placeholder="#engineering, #incidents"
            value={tota.config!.slackChannels}
            onSave={async (slackChannels) => void ((await tota.updateConfig({ slackChannels })) && (await tota.refreshInbox()))}
          />
        </Setting>
      </div>
    );
  }
  return (
    <div className="connect">
      <div className="connect-steps">
        <ol>
          <li><span>Create the app. Everything is filled in: choose your workspace, then click <b>Next</b> and <b>Create</b>.</span></li>
          <li><span>Click <b>Install to Workspace</b> and allow it. Some workspaces ask an administrator first.</span></li>
          <li><span>In <b>OAuth &amp; Permissions</b>, copy the <b>User OAuth Token</b> and paste it here.</span></li>
        </ol>
        <button className="btn" onClick={() => openLink(SLACK_APP_LINK)}>
          Create the Slack app
          <ExternalLink size={13} />
        </button>
        <p>This fills Today and your inbox, and gives tasks Slack’s own tools over MCP. It covers the channels you are in and your direct messages.</p>
      </div>
      <form
        className="connect-form"
        onSubmit={(e) => {
          e.preventDefault();
          void save(token.trim());
        }}
      >
        <label htmlFor="slack-token">User OAuth Token</label>
        <div>
          <input id="slack-token" className="field" type="password" autoComplete="off" placeholder="xoxp-…" value={token} onChange={(e) => setToken(e.target.value)} />
          {changing && (
            <button type="button" className="btn" disabled={busy} onClick={() => setChanging(false)}>
              Cancel
            </button>
          )}
          <button className="btn primary" disabled={busy || !token.trim()}>
            {busy ? 'Checking…' : 'Connect'}
          </button>
        </div>
        <p>Slack lets no app sign you in without one of its own in your workspace. The token stays on this computer. A bot token (xoxb-…) works too, without the tools.</p>
      </form>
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
  // A new token is for the same server, unless the user says otherwise.
  const change = () => {
    setForm({ host: tota.secrets.gitlabHost || 'gitlab.com', token: '' });
    setChanging(true);
  };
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
          <button className="btn" disabled={busy} onClick={change}>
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
  const ws = tota.workspace;
  return (
    <div className="panel">
      <Setting title="GitHub CLI" help={linkOf('github', tota) === 'on' ? undefined : <>Tota uses your <code>gh</code> login. Run <code>gh auth login</code> in a terminal, then check again.</>}>
        <Status tota={tota} service="github" as="Signed in as" />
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
