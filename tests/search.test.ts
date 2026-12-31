import { expect, test } from 'bun:test';
import { PER_GROUP, search, SETTINGS, type Found } from '../src/lib/search';

const e = (title: string, more: Partial<Found> = {}): Found => ({ id: title, group: 'Tasks', title, ...more });
const titles = (all: Found[], q: string) => search(all, q).flatMap((g) => g.items.map((i) => i.title));

test('every word has to fit, wherever it is', () => {
  const all = [e('Fix the cart total', { sub: 'storefront' }), e('Fix the login', { sub: 'api', words: 'pr #212' }), e('Café menu')];
  expect(titles(all, 'fix store')).toEqual(['Fix the cart total']);
  expect(titles(all, '#212')).toEqual(['Fix the login']);
  expect(titles(all, 'CAFE')).toEqual(['Café menu']);
  expect(titles(all, 'cart api')).toEqual([]);
});

test('the start of a title comes before the start of a word, and newer before older', () => {
  const all = [e('Recart'), e('The cart', { at: 1 }), e('A cart', { at: 5 }), e('Cart total'), e('Other', { words: 'cart' })];
  expect(titles(all, 'cart')).toEqual(['Cart total', 'A cart', 'The cart', 'Recart', 'Other']);
});

test('shows a few before anything is typed, and never a wall', () => {
  expect(titles([e('a', { first: true }), e('b')], ' ')).toEqual(['a']);
  expect(titles(Array.from({ length: 50 }, (_, i) => e(`task ${i}`)), 'task').length).toBe(PER_GROUP);
});

test('every setting can be found, under the name on its row and on the right tab', async () => {
  const read = async (f: string) => (await Bun.file(new URL(`../src/components/${f}.tsx`, import.meta.url)).text()).replaceAll('\r\n', '\n');
  const view = await read('SettingsView');
  const part = (name: string) => view.slice(view.indexOf(`function ${name}(`)).split(/\n}\n/)[0];
  const tabs = { agent: await read('AgentTab'), automation: await read('Automation'), appearance: part('AppearanceTab') + part('MenuBar'), limits: part('LimitsTab') };
  const rows = Object.entries(tabs).flatMap(([tab, src]) =>
    [...src.matchAll(/<Setting\b(?:(?!<Setting\b)[\s\S])*?\btitle=(?:"([^"]+)"|\{\w+ \? '([^']+)' : '([^']+)'\})/g)].flatMap((m) => m.slice(1).filter(Boolean).map((name) => `${tab}: ${name}`)),
  );
  // They are cards, and what is in them has the same name in each.
  expect(await read('Workflows')).toContain('data-setting="Workflows"');
  rows.push('workflows: Workflows');
  expect(rows.length).toBeGreaterThan(18);
  expect(SETTINGS.map(([name, tab]) => `${tab}: ${name}`).sort()).toEqual([...new Set(rows)].sort());
  // Names that come from data need a list of their own in Search.tsx. These have one, or are not settings to look for.
  const known = ['p.name', 'r.title', "pi.outdated ? 'Update pi' : 'Install pi'", "mac ? 'Keep Tota in the menu bar' : 'Keep Tota in the system tray'"];
  const dynamic = Object.values(tabs).flatMap((src) => [...src.matchAll(/<Setting\b(?:(?!<Setting\b)[\s\S])*?\btitle=\{([^}]+)\}/g)].map((m) => m[1]));
  expect(dynamic.filter((d) => !known.includes(d) && !d.includes('homeName'))).toEqual([]);
  const search = await read('Search');
  expect(search.includes('PLANS.map') && search.includes('ROWS.map')).toBe(true);
});

test('a pull request is found by its number', async () => {
  globalThis.localStorage ??= { getItem: () => null, setItem: () => {} } as unknown as Storage;
  const { numberOf } = await import('../src/components/Search');
  expect(numberOf('https://github.com/acme/app/pull/212')).toBe('pr #212');
  expect(numberOf('https://gitlab.com/a/b/-/merge_requests/7')).toBe('pr #7');
  expect(numberOf('https://github.com/acme/app/issues/9')).toBe('#9');
  expect(titles([e('Saved carts', { words: numberOf('https://github.com/acme/app/pull/212') })], 'PR #212')).toEqual(['Saved carts']);
  expect(numberOf('')).toBe('');
});
