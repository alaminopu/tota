import { expect, test } from 'bun:test';
import { parseDiff, unfold } from '../src/components/Diff';
import { canComment, lineOf, settle, sideOf, type Draft } from '../src/lib/comments';

const rows = parseDiff(`diff --git a/a b/a
@@ -10,5 +10,6 @@
 const a = 1;
-const old = 2;
+const next = 2;
+run(next);
 }
 const z = 9;
 run(next);`)[0];
const draft = (d: Partial<Draft>): Draft => ({ id: '1', path: 'a', side: 'RIGHT', line: 11, code: 'const next = 2;', body: 'x', sha: 'old', ...d });
const now = (d: Partial<Draft>) => settle([draft(d)], 'new', (p) => (p === 'a' ? rows : undefined));

test('comments follow their line after new commits, or say it is gone', () => {
  expect(now({ line: 40, near: ['const a = 1;', ''] }).placed[0]).toMatchObject({ line: 11, sha: 'new', body: 'x' });
  // The nearest of two equal lines.
  expect([now({ code: 'run(next);', line: 11 }), now({ code: 'run(next);', line: 18 })].map((r) => r.placed[0].line)).toEqual([12, 15]);
  // Each side keeps to itself.
  expect(now({ code: 'const old = 2;', side: 'LEFT', line: 11 }).placed[0].line).toBe(11);
  expect(now({ code: 'const old = 2;' }).lost).toHaveLength(1);
  // A bracket far away is another bracket.
  expect(now({ code: '}', line: 12 }).placed).toHaveLength(1);
  expect(now({ code: '}', line: 90 }).lost).toHaveLength(1);
  expect(now({ path: 'gone' }).lost).toHaveLength(1);
  // The same commit is never second-guessed.
  expect(now({ sha: 'new', code: 'anything', line: 77 }).placed[0].line).toBe(77);
});

test('the same words in another block are not the same line', () => {
  const far = parseDiff(`diff --git a/a b/a
@@ -300,3 +300,4 @@
 if (x) {
+  y();
 } else {
   z();`)[0];
  const at = (near?: [string, string]) => settle([draft({ code: '} else {', line: 120, near })], 'new', () => far);
  expect(at(['  open();', '  close();']).lost).toHaveLength(1);
  expect(at().lost).toHaveLength(1);
  expect(at(['  y();', 'gone']).placed[0].line).toBe(302);
});

test('only lines of the diff itself can be commented on', () => {
  const all = unfold(rows, { 0: 3 }, Array.from({ length: 20 }, (_, i) => `l${i + 1}`));
  const ok = all.filter(canComment);
  expect(ok.length).toBe(7);
  expect(ok.slice(0, 3).map((r) => [sideOf(r), lineOf(r)])).toEqual([['RIGHT', 10], ['LEFT', 11], ['RIGHT', 11]]);
  expect(all.some((r) => r.newNo === 9 && !canComment(r))).toBe(true);
});
