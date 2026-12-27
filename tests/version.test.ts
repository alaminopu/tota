import { expect, test } from 'bun:test';

test('the version is the same everywhere', async () => {
  const read = (path: string) => Bun.file(`${import.meta.dir}/../${path}`).text();
  const { version } = JSON.parse(await read('package.json'));
  expect(JSON.parse(await read('src-tauri/tauri.conf.json')).version).toBe(version);
  expect((await read('src-tauri/Cargo.toml')).match(/^version = "(.+)"/m)?.[1]).toBe(version);
  expect((await read('src-tauri/Cargo.lock')).match(/name = "tota"\r?\nversion = "(.+)"/)?.[1]).toBe(version);
});
