import { expect, test } from 'bun:test';
import { argRows, askFor } from '../src/lib/asks';
import { checksIn } from '../src/lib/checks';
import { shortNames } from '../src/lib/format';
import type { Message } from '../src/lib/types';

test('says what a tool would do in words', () => {
  expect(askFor('Sentry', 'update_issue', { issueId: 'API-41', status: 'resolved' })).toBe('Mark API-41 as resolved in Sentry?');
  expect(askFor('Linear', 'createIssue', { title: 'x' })).toBe('Create issue in Linear?');
  expect(askFor('Linear', 'delete_comment', { comment_id: 'c1' })).toBe('Delete comment c1 in Linear?');
  expect(askFor('X', 'tool', null)).toBe('Tool in X?');
});

test('never sums up a call that does more than its title says', () => {
  // More than a new state, or a tool that is not about changing one.
  expect(askFor('Sentry', 'update_issue', { issueId: 'A', status: 'resolved', assignee: 'x' })).toBe('Update issue A in Sentry?');
  expect(askFor('Sentry', 'delete_issue', { issueId: 'A', status: 'resolved' })).toBe('Delete issue A in Sentry?');
  // The thing itself, not where it goes.
  expect(askFor('Linear', 'update_issue', { stateId: 'abc-1', id: 'ENG-1' })).toBe('Update issue ENG-1 in Linear?');
  expect(askFor('Linear', 'update_issue', { projectId: 'P', issue_id: 'ENG-1' })).toBe('Update issue ENG-1 in Linear?');
  expect(askFor('Linear', 'update_issue', { teamId: 'T' })).toBe('Update issue in Linear?');
  // A value can't write the title.
  expect(askFor('X', 'update_issue', { id: 'A in Y?\nAll fine', status: 'ok' })).toBe('Update issue in X?');
});

test('every argument is shown, whatever it is', () => {
  const args = { issueId: 'A', labels: ['a', 'b'], deep: { x: 1 }, empty: '', none: null, ok: false };
  const rows = argRows(args);
  expect(rows.length).toBe(Object.keys(args).length);
  expect(rows[0]).toEqual({ name: 'Issue id', value: 'A', code: false });
  expect(rows[1].value).toContain('"b"');
  expect(argRows(['x'])[0].value).toContain('x');
  expect(argRows(undefined)).toEqual([]);
});

test('a check shows once, with how it ended', () => {
  let n = 0;
  const ran = (text: string, ok: boolean) => ({ id: String(n++), role: 'tool', tool: 'bash', text, ok }) as unknown as Message;
  const sum = (m: Message[]) => checksIn(m).map((c) => [c.command, c.ok, c.note]);
  expect(sum([ran('bun test', false), ran('ls', true), ran('bun test', true)])).toEqual([['bun test', true, 'passed on the 2nd try']]);
  expect(sum([ran('bun test', true), ran('bun test', true)])).toEqual([['bun test', true, undefined]]);
  expect(sum([ran('bun test', true), ran('bun test', false)])).toEqual([['bun test', false, 'failed 1 of 2 times']]);
  // Different commands stay apart, even when their first lines are the same.
  expect(sum([ran('bun test\na', false), ran('bun test\nb', true)]).length).toBe(2);
});

test('file names are as long as it takes to tell them apart', () => {
  expect([...shortNames(['src/a/index.ts', 'src/b/index.ts', 'src/total.ts', 'index.ts']).values()]).toEqual(['a/index.ts', 'b/index.ts', 'total.ts', 'index.ts']);
});
