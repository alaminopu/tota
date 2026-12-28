import { expect, test } from 'bun:test';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import SettingsView, { signIns } from '../src/components/SettingsView';
import type { Tota } from '../src/lib/useTota';

globalThis.localStorage ??= { getItem: () => null, setItem: () => {} } as unknown as Storage;

const no = () => {};
const app = (...services: { enabled: boolean; status: string }[]) =>
  ({
    integrations: services.map((s, i) => ({ id: `${i}`, name: `S${i}`, preset: '', url: 'https://x.example', command: '', tools: [], hasToken: false, ...s })),
    runs: [], secrets: {}, config: { recentWorkspaces: [], desk: { projects: {} } },
  }) as unknown as Tota;

test('a service that waits for a sign-in is counted, wherever its page is', () => {
  const tota = app({ enabled: true, status: 'signin' }, { enabled: false, status: 'signin' }, { enabled: true, status: 'connected' });
  expect(signIns(tota)).toBe(1);
  const page = renderToStaticMarkup(<SettingsView tota={tota} tab="activity" onTab={no} source={null} onSource={no} onOpen={no} onProject={no} />);
  expect(page).toContain('Integrations<span class="nav-count">1</span>');
  expect(page).toContain('All tasks');
  expect(signIns(app({ enabled: true, status: 'connected' }))).toBe(0);
});
