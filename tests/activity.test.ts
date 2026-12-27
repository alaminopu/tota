import { expect, test } from 'bun:test';
import { Glob } from 'bun';

test('everything Tota writes down has a name and an icon in Activity', async () => {
  const root = `${import.meta.dir}/..`;
  const actions = new Set<string>();
  for await (const f of new Glob('*.rs').scan(`${root}/src-tauri/src`)) {
    for (const m of (await Bun.file(`${root}/src-tauri/src/${f}`).text()).matchAll(/\baudit\(\s*"(\w+)"/g)) actions.add(m[1]);
  }
  expect(actions.size).toBeGreaterThan(5);
  const [names, icons] = await Promise.all(['lib/format.ts', 'components/marks.tsx'].map((f) => Bun.file(`${root}/src/${f}`).text()));
  const without = (text: string) => [...actions].filter((a) => !new RegExp(`\\b${a}: `).test(text));
  expect({ names: without(names), icons: without(icons) }).toEqual({ names: [], icons: [] });
});
