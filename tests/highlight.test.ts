import { expect, test } from 'bun:test';
import { highlight, known, languageOf, looksLikeShell } from '../src/lib/highlight';
import { colorRows, parseDiff } from '../src/components/Diff';

const kinds = (code: string, lang: string) =>
  highlight(code, lang).flat().filter((t) => t.kind).map((t) => [t.kind!.replace(/hljs-/g, '').split(' ')[0], t.text.trim()]);
const text = (code: string, lang?: string) => highlight(code, lang).map((l) => l.map((t) => t.text).join('')).join('\n');

test('never changes the code itself', () => {
  const samples: [string, string | undefined][] = [
    ['cd /a\nfor w in a b; do cmp .env ../x-$w/.env; done\n', 'bash'],
    ['git branch -d a/b \\\n  c/d \\\n  e\n\n', 'bash'],
    ['A=1 sudo rm -rf "$HOME/x" && echo \'<b>\' | tee -a f; (cd x)', 'sh'],
    ['const a = `x\n${b}\n`; // <script>\n', 'ts'],
    ['"""a\nb"""\r\nx = 1', 'python'],
    ['plain <text> & more\n', undefined],
    ['x', 'no-such-language'],
    ['', 'ts'],
  ];
  for (const [code, lang] of samples) expect(text(code, lang)).toBe(code);
});

test('shell commands and flags get a color, continued lines do not become commands', () => {
  const got = kinds('git branch -d feat/a \\\n  perf/b\nfor w in x; do\n  git worktree remove "$w"\ndone\nA=1 && npm run -s build', 'bash');
  const commands = got.filter(([k]) => k === 'title').map(([, t]) => t);
  expect(commands).toEqual(['git', 'git', 'npm']);
  expect(got).toContainEqual(['attr', '-d']);
  expect(got.filter(([k]) => k === 'keyword').map(([, t]) => t)).toEqual(['for', 'in', 'do', 'done']);
});

test('finds the language of a file', () => {
  expect(languageOf('src/App.tsx')).toBe('tsx');
  expect(languageOf('a/Cargo.toml')).toBe('ini');
  expect(languageOf('Dockerfile')).toBe('bash');
  expect(languageOf('C:\\app\\Dockerfile')).toBe('bash');
  expect(languageOf('LICENSE')).toBeUndefined();
  expect(known('shell')).toBeDefined();
});

test('a very long file stays plain', () => {
  expect(highlight('let a = 1;\n'.repeat(20_000), 'ts').flat().some((t) => t.kind)).toBe(false);
});

test('diff rows keep their text, and a comment over several lines stays one', () => {
  const rows = parseDiff('diff --git a/a.ts b/a.ts\n@@ -1,3 +1,4 @@\n /* one\n-two\n+two const\n+three\n */\n@@ -9 +10 @@\n+const x = 1;')[0];
  const colors = colorRows(rows, 'ts');
  rows.forEach((r, i) => r.kind !== 'hunk' && expect(colors[i]!.map((t) => t.text).join('')).toBe(r.text));
  const kind = (text: string) => colors[rows.findIndex((r) => r.text === text)]![0].kind;
  expect(kind('two const')).toBe('hljs-comment');
  expect(kind('const x = 1;')).toBe('hljs-keyword');
});

test('recognizes commands without a language', () => {
  expect(looksLikeShell('git worktree list')).toBe(true);
  expect(looksLikeShell('# first\ncd /a')).toBe(true);
  expect(looksLikeShell('Total: 3 files')).toBe(false);
  expect(looksLikeShell('go')).toBe(false);
  expect(looksLikeShell('make sure the tests pass')).toBe(false);
  expect(looksLikeShell('go to the settings page')).toBe(false);
  expect(looksLikeShell('make test')).toBe(true);
  expect(looksLikeShell('make -j4 test')).toBe(true);
  expect(looksLikeShell('go env')).toBe(true);
  expect(looksLikeShell('go version go1.22.1 linux/amd64')).toBe(false);
  expect(looksLikeShell('go work on the tests')).toBe(false);
  expect(looksLikeShell('go test ./...')).toBe(true);
});
