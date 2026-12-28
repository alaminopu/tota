import { expect, test } from 'bun:test';
import { collect, dismissItems, inboxOf, restoreItem, sortInbox, otherHost, quote } from '../src/lib/inbox';
import type { Inbox, Run } from '../src/lib/types';

const on = (items: unknown[], account = '') => ({ configured: true, account, items });
const inbox = (issueAt = '2026-01-02T00:00:00Z') =>
  ({
    linear: on([{ id: 'i1', identifier: 'ENG-1', title: 'Issue', description: 'x', url: '', priority: 0, state: 'Todo', labels: [], assignee: '', updatedAt: issueAt }]),
    jira: on([]),
    gitlab: on([]),
    sentry: on([]),
    github: on([{ number: 7, title: 'PR', branch: 'b', url: 'https://github.com/a/b/pull/7', author: 'me', isDraft: false, checks: 'pass', updatedAt: '2026-01-03T00:00:00Z' }]),
    slack: on([
      { channelId: 'C', channel: 'eng', ts: '1767225600.0001', user: 'Sam', text: 'Hi', isBot: false },
      { channelId: 'C', channel: 'eng', ts: '1767225601.0001', user: 'Bot', text: 'Beep', isBot: true },
    ]),
  }) as Inbox;
const run = (kind: string, id: string, workspace = '/a') => ({ source: { kind, id }, workspace }) as Run;
const keys = (items: { source: string }[]) => items.map((i) => i.source);

test('lists every source newest first, without bots', () => {
  expect(keys(collect(inbox()))).toEqual(['github', 'linear', 'slack']);
  const [first] = collect({ ...inbox(), jira: on([{ ...inbox().linear.items[0], updatedAt: '2026-02-01T00:00:00+01:00' }]) });
  expect([first.key, first.request.source!.kind, first.request.prompt.split('\n')[0]]).toEqual(['jira:i1', 'jira', 'Resolve Jira issue ENG-1.']);
});

test('dismissing hides an item until it has newer activity', () => {
  const items = collect(inbox());
  const gone = dismissItems({}, [items[1]]);
  expect(keys(sortInbox(items, [], gone).todo)).toEqual(['github', 'slack']);
  expect(keys(sortInbox(items, [], gone).dismissed)).toEqual(['linear']);
  // One second later is enough, whatever this computer's clock says.
  const later = collect(inbox('2026-01-02T00:00:01Z'));
  expect(keys(sortInbox(later, [], gone).todo)).toEqual(['github', 'linear', 'slack']);
});

test('a dismissed item can be put back', () => {
  const items = collect(inbox());
  expect(sortInbox(items, [], restoreItem(dismissItems({}, items), items[0])).todo).toEqual([items[0]]);
});

test('items with a task are handed off, even when dismissed', () => {
  const items = collect(inbox());
  const out = sortInbox(items, [run('linear', 'i1')], dismissItems({}, items), '/a');
  expect(keys(out.handed)).toEqual(['linear']);
});

test('the same PR number in another project is a different PR', () => {
  const items = collect(inbox());
  expect(sortInbox(items, [run('github', '7', '/b')], {}, '/a').handed).toEqual([]);
  expect(keys(sortInbox(items, [run('github', '7', '/a')], {}, '/a').handed)).toEqual(['github']);
});

test('filters by source', () => {
  expect(keys(sortInbox(collect(inbox()), [], {}, '/a', 'slack').todo)).toEqual(['slack']);
});

test('a Slack message is dismissed with a whole number, which is all the app can save', () => {
  const off = { configured: false, account: '', items: [] };
  const [item] = collect({ linear: off, jira: off, github: off, gitlab: off, sentry: off, slack: { ...off, items: [{ channelId: 'C1', channel: 'help', ts: '1767225600.000123', user: 'Sam', text: 'Hi', isBot: false }] } });
  expect(Number.isInteger(dismissItems({}, [item])[item.key])).toBe(true);
  expect(sortInbox([item], [], dismissItems({}, [item])).dismissed).toHaveLength(1);
});

test('a project shows its own work, and what has no project yet', () => {
  const here = (homes: Record<string, string>, path: string) => keys(inboxOf(inbox(), homes, path, [], {}).todo);
  expect(here({}, '/a')).toEqual(['github', 'linear', 'slack']);
  expect(here({ ENG: '/b', '#eng': '/a' }, '/a')).toEqual(['github', 'slack']);
  expect(here({ ENG: '/b', '#eng': '/a' }, '/b')).toEqual(['github', 'linear']);
  // Their project was removed.
  expect(here({ ENG: '', '#eng': '' }, '/a')).toEqual(['github']);
});

test('only the place the code can be in is offered', () => {
  expect(['git@github.com:a/b.git', 'https://gitlab.com/a/b', 'git@gitlab.acme.dev:a/b.git', 'https://git.acme.dev/a/b', undefined].map(otherHost)).toEqual(['gitlab', 'github', 'github', null, 'gitlab']);
});

test('a pull request is mine when I opened it', () => {
  const mine = (account: string) => collect({ ...inbox(), github: on(inbox().github.items, account) } as Inbox).find((i) => i.source === 'github')!.mine;
  expect([mine('Me'), mine('lena'), mine('')]).toEqual([true, false, false]);
});

test('nothing ends quoted text early, however many signs there are', () => {
  for (let n = 3; n < 12; n++) expect(quote('Slack', `a ${'>'.repeat(n)} b`).match(/>>>/g)).toHaveLength(1);
  expect(quote('Slack', 'a >> b')).toContain('a >> b');
});
