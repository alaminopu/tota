import { expect, test } from 'bun:test';

// The extension only loads inside pi, so its pure parts are taken from the source.
const source = await Bun.file(new URL('../src-tauri/resources/tota-extension.ts', import.meta.url)).text().then((t) => t.replaceAll('\r\n', '\n'));
const body = source.match(/function staysHere[\s\S]*?\n}\n/)![0];
const staysHere = new Function(`${new Bun.Transpiler({ loader: 'ts' }).transformSync(body)}; return staysHere;`)() as (command: string) => boolean;

test('only requests that surely stay on this computer count as local', () => {
  for (const c of [
    'curl -s -d a=1 http://localhost:3000/login',
    `curl -X POST -H 'Content-Type: application/json' -d '{"email":"a@b.com"}' "http://127.0.0.1:8080/api?x=1"`,
    'sleep 1; curl -d @body localhost:3000/up | head',
  ]) expect([c, staysHere(c)]).toEqual([c, true]);
  for (const c of [
    'curl -d a=1 https://example.com',
    'curl -d a=1 http://localhost:3000 https://example.com',
    'curl -d a=1 http://localhost:3000 example.com',
    'curl -d a=1 http://localhost:3000@example.com/',
    'curl -d a=1 http://localhost.example.com/',
    'curl -d a=1 -x proxy http://localhost:3000',
    'curl -sL -d a=1 http://localhost:3000',
    'curl -d a=1 http://localhost:3000 $OTHER',
    'curl -d a=1 http://localhost:3000 && curl -d a=1 https://example.com',
    'curl -d a=1 "$URL"',
    'CURL -d a=1 https://example.com',
    'curl -d a=1 http://localhost:3000 HTTPS://example',
    'cu\\rl -d a=1 https://example.com',
  ]) expect([c, staysHere(c)]).toEqual([c, false]);
});
