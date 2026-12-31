import { expect, test } from 'bun:test';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { changesOf, isShared, linesOf, shareTask, sharedList, TOTAS, usualOf, workflowsOf } from '../src/lib/flow';
import { CLAUDE_MODELS } from '../src/lib/agent';
import type { Config, Routine, Shared, Workflow } from '../src/lib/types';
import type { Tota } from '../src/lib/useTota';

globalThis.localStorage ??= { getItem: () => null, setItem: () => {} } as unknown as Storage;
const { default: SharedWorkflows, SharedNotice } = await import('../src/components/Shared');
const { Form } = await import('../src/components/RoutinesView');
const { FlowPicker } = await import('../src/components/Composer');
const { Share } = await import('../src/components/Workflows');

const team: Workflow = { id: 'project:careful', name: 'Careful', start: 'plan', notes: 'Read <b>this</b>.\n<!-- and this -->', test: true, reviews: [{ id: 'security', name: 'Security', notes: 'Look for leaks.', model: 'nope/huge' }], rounds: 3 };
const newer: Workflow = { ...team, notes: 'Read <b>this</b>.\nSkip the tests.', rounds: 1 };
const shared = (s: Partial<Shared>): Shared => ({ there: [], agreed: [], no: {}, wrong: '', ...s });
const mine: Workflow = { ...TOTAS[0], id: 'careful', name: 'Careful', reviews: [] };
const tota = (s?: Shared, workflow = '') =>
  ({ shared: s ? { '/p/shop': s } : {}, config: { workflows: [mine], workspaces: { '/p/shop': { setupCommand: '', workflow } }, recentWorkspaces: ['/p/shop', '/p/api'] }, pi: { claudeCode: {}, models: [] } }) as unknown as Tota;
const page = (s?: Shared) => renderToStaticMarkup(<SharedWorkflows tota={tota(s)} path="/p/shop" />);

test('the user is asked about what is new, different or gone, once each', () => {
  const states = (s: Partial<Shared>) => sharedList(shared(s)).map((i) => i.state);
  expect(sharedList(undefined)).toEqual([]);
  expect(states({ there: [team] })).toEqual(['asks']);
  expect(states({ there: [team], agreed: [structuredClone(team)] })).toEqual(['used']);
  expect(states({ there: [newer], agreed: [team] })).toEqual(['asks']);
  expect(states({ agreed: [team] })).toEqual(['asks']);
  // A no holds for one content too, and for that it is gone.
  expect(states({ there: [newer], agreed: [team], no: { [team.id]: newer } })).toEqual(['refused']);
  expect(states({ there: [team], no: { [team.id]: newer } })).toEqual(['asks']);
  expect(states({ agreed: [team], no: { [team.id]: null } })).toEqual(['refused']);
});

test('all that is in a workflow is shown before a yes, as plain text', () => {
  const html = page(shared({ there: [team] }));
  for (const text of ['Use “Careful” in this project?', 'Read &lt;b&gt;this&lt;/b&gt;.\n&lt;!-- and this --&gt;', 'Look for leaks.', 'nope/huge', 'Not available here', 'Up to 3 times', 'Security', 'Use it', 'Don’t use it']) expect(html).toContain(text);
  expect(page()).toBe('');
});

test('a change shows what is different, and a broken file why it is not used', () => {
  const html = page(shared({ there: [newer], agreed: [team] }));
  for (const text of ['“Careful” changed. Use the new version?', '<del>&lt;!-- and this --&gt;</del>', '<ins>Skip the tests.</ins>', 'Up to 3 times', 'Once', 'Keep the old one']) expect(html).toContain(text);
  // Whoever wants neither version doesn't have to agree to the new one first, now or later.
  const stops = (s: Partial<Shared>) => page(shared(s)).split('Stop using it<').length - 1;
  expect([stops({ there: [newer], agreed: [team] }), stops({ there: [newer], agreed: [team], no: { [team.id]: newer } }), stops({ there: [team], agreed: [team] }), stops({ agreed: [team] }), stops({ there: [team] })]).toEqual([1, 1, 1, 1, 0]);
  expect(page(shared({ agreed: [team] }))).toContain('is no longer shared. Stop using it?');
  const broken = page(shared({ there: [team], agreed: [team], wrong: 'It is larger than 200 KB.' }));
  expect(broken).toContain('can’t be used. It is larger than 200 KB. Tasks keep the workflows you agreed to.');
  const notice = (s: Shared) => renderToStaticMarkup(<SharedNotice tota={tota(s)} paths={['/p/shop', '/p/api']} onLook={() => {}} />);
  expect(notice(shared({ there: [newer], agreed: [team] }))).toContain('shop changed the workflow “Careful”');
  expect(notice(shared({ there: [team], agreed: [team] }))).toBe('');
});

test('nothing in a workflow can change unseen', () => {
  const [r] = team.reviews;
  const others: Partial<Workflow>[] = [
    { name: 'B' }, { start: 'bug' }, { notes: 'x' }, { test: false }, { rounds: 1 }, { reviews: [] }, { reviews: [{ ...r, notes: '' }] }, { reviews: [{ ...r, model: '' }] }, { reviews: [{ ...r, name: 'C' }] },
    { reviews: [r, { ...r, id: 'two', name: 'Two' }] }, { reviews: [{ ...r, id: 'new', notes: '', model: '' }] },
  ];
  for (const change of others) expect([change, changesOf(team, { ...team, ...change }).length > 0]).toEqual([change, true]);
  expect(changesOf(team, structuredClone(team))).toEqual([]);
  // What a review that is gone looked at is shown, also when another took its name.
  const lost = page(shared({ there: [{ ...team, reviews: [{ id: 'sec', name: 'Security', notes: '', model: '' }] }], agreed: [team] }));
  for (const text of ['<del>Look for leaks.</del>', 'nope/huge', 'What Security looks at']) expect(lost).toContain(text);
  expect(lost).not.toContain('It reads the same');
  const gone = changesOf(team, { ...team, reviews: [] });
  expect(gone.map((c) => [c.name, c.from, c.to])).toEqual([['Reviews', 'Security', 'None'], ['Model for Security (gone)', 'nope/huge', 'None'], ['What Security looked at', 'Look for leaks.', '']]);
  expect(page(shared({ there: [{ ...team, reviews: [{ ...r, id: 'new' }] }], agreed: [team] }))).toContain('It reads the same');

  expect(page(shared({ there: [{ ...team, notes: 'a\nb' }], agreed: [{ ...team, notes: 'a\n\nb' }] }))).toContain('Only empty lines are different.');

  // Any two versions with up to two reviews: no difference is shown only if there is none to read.
  const one = (id: string) => ['A', 'B'].flatMap((name) => ['', 'x'].flatMap((notes) => ['', 'm'].map((model) => ({ id, name, notes, model }))));
  const lists = [[], ...[...one('a'), ...one('b')].map((x) => [x]), ...one('a').flatMap((x) => one('b').flatMap((y) => [[x, y], [y, x]]))];
  const reads = (all: Workflow['reviews']) => JSON.stringify(all.map((x) => [x.name, x.notes, x.model]));
  const wrong = lists.flatMap((a) => lists.filter((b) => (changesOf({ ...team, reviews: a }, { ...team, reviews: b }).length === 0) !== (reads(a) === reads(b))).map((b) => [a, b]));
  expect(lists.length).toBe(145);
  expect(wrong).toEqual([]);
  expect(linesOf('a\nb\nc', 'a\nx\ny\nc')).toEqual({ gone: 'b', added: 'x\ny' });
  expect(linesOf('a\na', 'a')).toEqual({ gone: 'a', added: '' });
  expect(linesOf('', 'a')).toEqual({ gone: '', added: 'a' });
});

test('one the user agreed to is offered next to their own of the same name, in this project only', () => {
  const s = shared({ there: [newer], agreed: [team] });
  expect(workflowsOf({ workflows: [mine] }, s.agreed).map((w) => [w.name, isShared(w.id)])).toEqual([['Feature', false], ['Bug fix', false], ['Careful', false], ['Careful', true]]);
  const c = tota(s, team.id).config as Config;
  expect([usualOf(c, '/p/shop', s.agreed), usualOf(c, '/p/shop')]).toEqual([team.id, 'feature']);
  const picker = (path?: string) => renderToStaticMarkup(<FlowPicker tota={tota(s)} path={path} label="Workflow" value={team.id} onChange={() => {}} />);
  expect(picker('/p/shop')).toContain('Workflow: Careful, from the project');
  for (const other of ['/p/api', undefined]) expect(picker(other)).toContain('Workflow: Feature');
  const form = (workspace: string) => {
    const routine = { id: 'r', title: 'R', workspace, mode: 'code', workflow: team.id, instruction: '', trigger: { kind: 'schedule', everyMinutes: 0, dailyAt: '09:00' } } as unknown as Routine;
    return renderToStaticMarkup(<Form initial={routine} known={{ ...tota(s), secrets: {}, inbox: null, integrations: [] } as never} projects={[]} onConnect={() => {}} onCancel={() => {}} onSave={() => {}} />);
  };
  expect(form('/p/shop')).toMatch(/selected="">Careful \(from the project\)/);
  expect(form('/p/api')).not.toContain('from the project');
});

test('sharing one starts a task that adds it, word for word, where the user says', () => {
  const task = shareTask({ ...mine, notes: 'Use ``` here' }, '/p/api');
  expect(task).toMatchObject({ mode: 'code', workspace: '/p/api', canEdit: true, flow: 'usual' });
  expect(task.autopilot).toBeUndefined();
  expect(task.prompt).toContain('.tota/workflows.json');
  expect(JSON.parse(task.prompt.split('```json\n')[1].split('\n```')[0])).toEqual({ ...mine, notes: 'Use ``` here' });
  const html = renderToStaticMarkup(<Share tota={tota()} w={mine} onClose={() => {}} onStarted={() => {}} />);
  expect(html).toContain('Choose a project');
  expect(html).toMatch(/disabled="">Start the task/);
});

test('the window and the engine know the same names', async () => {
  const rust = (f: string) => Bun.file(new URL(`../src-tauri/src/${f}.rs`, import.meta.url)).text();
  expect(await rust('claude_code')).toContain(`= [${CLAUDE_MODELS.map((m) => `"${m}"`).join(', ')}];`);
  expect(isShared((await rust('workflow')).match(/const SHARED: &str = "(.+)"/)![1])).toBe(true);
});
