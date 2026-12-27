import { expect, test } from 'bun:test';
import { parseDiff, reach, TAIL, unfold } from '../src/components/Diff';
import { prFile, prView } from '../src/dev/pr';
import { fileLink, findFile, hostOf, isPr, prLabel } from '../src/lib/pr';

const file = Array.from({ length: 40 }, (_, i) => `line ${i + 1}`);
// Line 10 changed, a line was added after 20, and 31 to 32 were removed (they followed line 30 of the new file).
const diff = `diff --git a/a b/a
@@ -9,3 +9,3 @@ top
 line 9
-old 10
+line 10
 line 11
@@ -20 +20,2 @@
 line 20
+line 21
@@ -30,2 +30,0 @@
-gone 1
-gone 2`;
const rows = parseDiff(diff)[0];
const both = (r: { oldNo?: number; newNo?: number }) => [r.oldNo, r.newNo];

test('unfolds what a diff leaves out, with the right line numbers', () => {
  const hidden = (shown: Record<number, number>) => unfold(rows, shown, file).filter((r) => r.kind === 'hunk').map((r) => r.hidden);
  expect(hidden({})).toEqual([8, 8, 9]);
  expect(hidden({ 0: 3, 1: 99 })).toEqual([5, 9]);
  const all = unfold(rows, { 0: 99, 1: 99, 2: 99, [TAIL]: 99 }, file);
  expect(all.filter((r) => r.newNo).map((r) => r.text)).toEqual(file);
  expect(all.filter((r) => r.newNo).map((r) => r.newNo)).toEqual(file.map((_, i) => i + 1));
  const at = (n: number) => both(all.find((r) => r.newNo === n)!);
  expect([at(8), at(15), at(25), at(31), at(40)]).toEqual([[8, 8], [15, 15], [24, 25], [32, 31], [41, 40]]);
  expect(unfold(rows, { 0: 5 }, null).some((r) => r.text === 'line 5')).toBe(false);
});

test('knows what to unfold to reach a line', () => {
  for (const line of [1, 8, 10, 15, 21, 25, 30, 31, 40]) {
    const shown = unfold(rows, reach(rows, line), file);
    expect(shown.some((r) => r.newNo === line)).toBe(true);
  }
  expect(reach(rows, 10)).toEqual({});
});

test('finds the file an agent meant', () => {
  const files = ['src/a/x.ts', 'src/b/x.ts', 'src/y.ts'].map((path) => ({ path, status: 'M', additions: 0, deletions: 0 }));
  expect(findFile(files, './src/y.ts')?.path).toBe('src/y.ts');
  expect(findFile(files, 'y.ts')?.path).toBe('src/y.ts');
  expect(findFile(files, 'x.ts')).toBeUndefined();
  expect(findFile(files, 'zy.ts')).toBeUndefined();
});

test('pull request addresses and links', () => {
  expect(isPr('https://github.com/a/b/pull/7')).toBe(true);
  for (const no of ['', null, 'https://github.com/a/b/issues/7', 'http://github.com/a/b/pull/7', 'javascript:alert(1)']) expect(isPr(no)).toBe(false);
  expect(fileLink('https://github.com/a/b/pull/7/files', 'c0')('src/a b#.ts', 3)).toBe('https://github.com/a/b/blob/c0/src/a%20b%23.ts#L3');
});

test('the sample review points at the code it talks about', () => {
  const pr = prView('https://github.com/you/storefront/pull/209', '', '');
  const all = parseDiff(pr.diff);
  const line = (path: string, n: number) => prFile(path).split('\n')[n - 1];
  expect(line('src/cart/save.ts', 42)).toContain('find({ id })');
  expect(line('src/cart/price.ts', 18)).toContain('throw new Error');
  expect(line('src/pages/saved-carts.tsx', 31)).toContain('carts.map');
  // Every line a diff shows is really in the file.
  pr.files.forEach((f, i) => {
    for (const r of all[i]) if (r.newNo) expect(line(f.path, r.newNo)).toBe(r.text);
    expect(all[i].filter((r) => r.kind === 'add').length).toBe(f.additions);
  });
});

test('merge requests on GitLab are pull requests too', () => {
  const mr = 'https://git.acme.com/acme/web/shop/-/merge_requests/12';
  expect([isPr(mr), isPr(`${mr}/diffs`), isPr('https://gitlab.com/acme/shop/-/issues/12'), isPr('http://gitlab.com/a/b/-/merge_requests/1')]).toEqual([true, true, false, false]);
  expect([prLabel(mr, 12), prLabel('https://github.com/a/b/pull/12', 12), hostOf(mr), hostOf('https://github.com/a/b/pull/12')]).toEqual(['MR !12', 'PR #12', 'GitLab', 'GitHub']);
  expect(fileLink(mr, 'abc')('src/a b.ts', 4)).toBe('https://git.acme.com/acme/web/shop/-/blob/abc/src/a%20b.ts#L4');
});
