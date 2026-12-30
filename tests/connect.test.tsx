import { describe, expect, test } from 'bun:test';
import { Glob } from 'bun';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import InboxView from '../src/components/InboxView';
import IntegrationsView from '../src/components/IntegrationsView';
import RoutinesView, { Form } from '../src/components/RoutinesView';
import { linkOf, needs, newest, SERVICE_NAMES, type Link, type Service } from '../src/lib/connect';
import type { Inbox, Integration, Routine, Trigger } from '../src/lib/types';
import type { Tota } from '../src/lib/useTota';

// The inbox remembers its filter there.
globalThis.localStorage ??= { getItem: () => null, setItem: () => {} } as unknown as Storage;

const services = Object.keys(SERVICE_NAMES) as Service[];
const PRESET: Partial<Record<Service, string>> = { slack: 'slack', linear: 'linear', jira: 'atlassian', github: 'github', sentry: 'sentry' };
const nothing = { slack: false, slackAs: '', linear: false, jira: false, gitlab: false, gitlabHost: '', sentry: false, calendar: false };
const inboxWith = (on: Service | null, error: string | null = null) =>
  Object.fromEntries(services.map((s) => [s, { configured: s === on, account: '', error: s === on ? error : null, items: [], teamNote: '' }])) as unknown as Inbox;

/** Everything a connection can look like while the app runs, and the one right answer. */
const states: { name: string; of: (s: Service) => { saved: boolean; tools: false | Integration['status']; inbox: Inbox | null } | null; link: (s: Service) => Link }[] = [
  { name: 'never connected', of: () => ({ saved: false, tools: false, inbox: inboxWith(null) }), link: () => 'off' },
  { name: 'connected', of: (s) => ({ saved: true, tools: false, inbox: inboxWith(s) }), link: () => 'on' },
  { name: 'connected, and the service has a problem', of: (s) => ({ saved: true, tools: false, inbox: inboxWith(s, 'It is down.') }), link: () => 'on' },
  { name: 'just connected, with an inbox from before that', of: (s) => (s === 'github' ? null : { saved: true, tools: false, inbox: inboxWith(null) }), link: () => 'on' },
  { name: 'connected, and the inbox has not loaded', of: (s) => ({ saved: true, tools: false, inbox: null }), link: (s) => (s === 'github' ? 'checking' : 'on') },
  { name: 'just disconnected, with an inbox from before that', of: (s) => (s === 'github' ? null : { saved: false, tools: false, inbox: inboxWith(s) }), link: () => 'off' },
  { name: 'only its tools', of: (s) => (PRESET[s] ? { saved: false, tools: 'connected', inbox: inboxWith(null) } : null), link: () => 'tools' },
  { name: 'only its tools, not signed in yet', of: (s) => (PRESET[s] ? { saved: false, tools: 'signin', inbox: inboxWith(null) } : null), link: () => 'off' },
  { name: 'only its tools, which fail', of: (s) => (PRESET[s] ? { saved: false, tools: 'error', inbox: inboxWith(null) } : null), link: () => 'off' },
  { name: 'its tools and its own connection', of: (s) => (PRESET[s] ? { saved: true, tools: 'connected', inbox: inboxWith(s) } : null), link: () => 'on' },
];

const routine = (kind: Trigger['kind']): Routine => ({ id: 'r', title: 'T', enabled: true, workspace: '/p', mode: 'ask', instruction: 'x', createdAt: 0, trigger: { kind, channel: '#a', keyword: '', label: '', everyMinutes: 0, dailyAt: '09:00' } });
const no = () => {};

function app(service: Service, s: { saved: boolean; tools: false | Integration['status']; inbox: Inbox | null }): Tota {
  const tool = { id: 't', name: SERVICE_NAMES[service], preset: PRESET[service], url: 'https://x.example', command: '', enabled: true, status: s.tools, tools: [], hasToken: false } as unknown as Integration;
  return {
    inbox: s.inbox, inboxLoading: false, integrations: s.tools ? [tool] : [], runs: [], paused: false,
    secrets: { ...nothing, ...(service === 'github' ? {} : { [service]: s.saved }), slackAs: service === 'slack' && s.saved ? 'user' : '' },
    routines: service === 'gitlab' ? [] : [routine(service)],
    workspace: { path: '/p', remoteUrl: service === 'gitlab' ? 'https://gitlab.com/a/b.git' : 'https://github.com/a/b.git' },
    config: { recentWorkspaces: ['/p'], inboxDismissed: {}, desk: { projects: {} }, linearTeam: '', slackChannels: '' },
  } as unknown as Tota;
}

/** What each screen tells the user. */
function screens(service: Service, tota: Tota) {
  const page = renderToStaticMarkup(<IntegrationsView tota={tota} source={null} onSource={no} />);
  const row = page.split('id="source-').find((x) => x.startsWith(`${service}"`))!;
  const out: Record<string, boolean> = { integrations: row.includes('Connected') || row.includes('Problem') };
  if (tota.inbox) out.inbox = !renderToStaticMarkup(<InboxView tota={tota} onPr={no} onStarted={no} onSettings={no} />).includes(`Connect ${SERVICE_NAMES[service]}`);
  if (service !== 'gitlab') {
    out.routines = !renderToStaticMarkup(<RoutinesView tota={tota} onShowToday={no} onConnect={no} />).includes('class="warn"');
    out.form = !renderToStaticMarkup(<Form initial={routine(service)} known={tota} projects={[]} onConnect={no} onCancel={no} onSave={no} />).includes('class="warn"');
  }
  return out;
}

describe('every screen agrees on what is connected', () => {
  for (const service of services) {
    for (const state of states) {
      const now = state.of(service);
      if (!now) continue;
      test(`${SERVICE_NAMES[service]}: ${state.name}`, () => {
        const tota = app(service, now);
        const link = state.link(service);
        expect(linkOf(service, tota)).toBe(link);
        if (link === 'checking') return; // Nobody may say it is missing yet.
        const said = screens(service, tota);
        expect(said).toEqual(Object.fromEntries(Object.keys(said).map((k) => [k, link === 'on'])));
      });
    }
  }
});

test('with only the tools, a routine says so and what is missing', () => {
  const need = needs({ kind: 'sentry' }, app('sentry', { saved: false, tools: 'connected', inbox: inboxWith(null) }))!;
  expect(need.text).toContain('tools are connected');
  expect(need.text).not.toContain('isn’t connected');
  expect(need).toMatchObject({ service: 'sentry', action: 'Add token' });
});

test('GitLab starts pull request routines too, and a schedule needs nothing', () => {
  const lab = app('gitlab', { saved: true, tools: false, inbox: inboxWith('gitlab') });
  expect(needs({ kind: 'github' }, lab)).toBeNull();
  expect(needs({ kind: 'schedule' }, lab)).toBeNull();
});

test('an answer that was overtaken does not count', () => {
  const ask = newest();
  const [first, second] = [ask(), ask()];
  expect([first(), second()]).toEqual([false, true]);
});

test('no screen decides for itself whether a service is connected', async () => {
  const own: string[] = [];
  for await (const f of new Glob('**/*.{ts,tsx}').scan(`${import.meta.dir}/../src`)) {
    if (/lib[\\/]connect\.ts$|^dev[\\/]/.test(f)) continue;
    if (/\.configured\b/.test(await Bun.file(`${import.meta.dir}/../src/${f}`).text())) own.push(f);
  }
  expect(own).toEqual([]);
});

test('the inbox asks who you are in Slack until it knows, as only messages to you belong there', () => {
  const tota = app('slack', { saved: true, tools: false, inbox: inboxWith('slack') });
  const page = (slackUser: string) => renderToStaticMarkup(<InboxView tota={{ ...tota, config: { ...tota.config!, desk: { ...tota.config!.desk, slackUser } } }} onPr={no} onStarted={no} onSettings={no} />);
  expect([page('').includes('Choose your name'), page('U1').includes('Choose your name')]).toEqual([true, false]);
});

test('Slack messages for the user need to know who that is', () => {
  const tota = (slackAs: string, slackUser: string) => ({ ...app('slack', { saved: true, tools: false, inbox: null }), secrets: { ...nothing, slack: true, slackAs }, config: { desk: { slackUser } } }) as unknown as Tota;
  const need = (messages: Trigger['messages'], t: Tota) => needs({ kind: 'slack', messages }, t)?.action;
  expect([need('', tota('bot', '')), need('mentions', tota('user', '')), need('mentions', tota('bot', 'U1')), need('direct', tota('bot', 'U1')), need('direct', tota('user', 'U1'))]).toEqual([undefined, 'Choose', undefined, 'Change token', undefined]);
});
