import { expect, test } from 'bun:test';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { Moved } from '../src/components/PullRequest';
import ReportView, { openPoints, ReportSummary, stillThere } from '../src/components/Report';
import { HEAD, prFile } from '../src/dev/pr';
import { firstReview, secondReview } from '../src/dev/reviews';
import type { PrView, Report, Run } from '../src/lib/types';
import type { Tota } from '../src/lib/useTota';

const show = (report: Report) => renderToStaticMarkup(<ReportView report={report} onGo={() => {}} />);
/** Whether each of these comes after the one before it. */
const inOrder = (html: string, all: string[]) => {
  let from = 0;
  for (const x of all) {
    const at = html.indexOf(x, from);
    expect(at, x).toBeGreaterThanOrEqual(0);
    from = at + 1;
  }
};

test('a report says what changes, what could break and what is missing', () => {
  const html = show(firstReview);
  inOrder(html, ['Findings', 'What it means', 'Impact', 'up to 20 carts', 'src/cart/save.ts:16', 'Breaking changes', 'throws for a product', 'src/cart/price.ts:18', 'Gaps', 'No test opens', 'What this change does']);
  // Nothing to say is said plainly.
  const none = show({ ...firstReview, impact: [], breaking: [], gaps: [] });
  for (const has of ['Nothing changes for users', 'None. Nothing that depends on this', 'Nothing is missing']) expect(none).toContain(has);
});

test('a report from an older version opens without the new parts', () => {
  const { verdict, summary, walkthrough, findings } = firstReview;
  // The engine writes null for what an old report never had.
  for (const old of [{ verdict, summary, walkthrough, findings }, { verdict, summary, walkthrough, findings, impact: null, breaking: null, gaps: null, earlier: [], missed: '' }]) {
    const html = show(old);
    inOrder(html, ['Findings', 'Anyone signed in', 'What this change does']);
    for (const not of ['What it means', 'Breaking', 'Earlier findings', 'class="warn', 'New findings']) expect(html).not.toContain(not);
    expect(renderToStaticMarkup(<ReportSummary report={old} />)).toContain('Anyone signed in');
  }
});

test('a second review starts with what became of the first', () => {
  // In any order: the open ones come first.
  const html = show({ ...secondReview, earlier: [...secondReview.earlier!].reverse() });
  inOrder(html, ['3 still open', 'Earlier findings and comments', 'Still open.', 'Fixed.', 'No longer applies.', 'New findings', 'Two saves at once', 'What it means']);
  expect(html.lastIndexOf('Still open.')).toBeLessThan(html.indexOf('Fixed.'));
  for (const e of secondReview.earlier!) inOrder(html, [e.title, e.proof.split('`').pop()!.trim().slice(0, 20)]);
  expect(html).toContain('Comment by noor');
  expect(show({ ...secondReview, missed: 'The comments could not be read.' })).toContain('The comments could not be read.');

  expect(openPoints(secondReview)).toBe(4);
  // On Today the open ones come first too, and next to the code are those that are not on the pull request already.
  inOrder(renderToStaticMarkup(<ReportSummary report={secondReview} />), ['Anyone signed in', 'A deleted product', 'Can we ask', 'and 1 more']);
  expect(stillThere(secondReview).map((f) => [f.title, f.line])).toEqual([['Anyone signed in can open any saved cart', 42], ['A deleted product breaks the whole cart', 18]]);
  expect(stillThere(firstReview)).toEqual([]);
});

test('the sample reviews point at code that is there', () => {
  const line = (f: { file: string; line?: number | null }) => prFile(f.file).split('\n')[f.line! - 1];
  const at = (part: string) => line([...secondReview.earlier!, ...secondReview.findings, ...firstReview.impact!, ...firstReview.breaking!, ...firstReview.gaps!].find((x) => ('title' in x ? x.title : x.text).includes(part))!);
  expect([at('throws away'), at('empty carts'), at('Two saves'), at('up to 20'), at('replaces the one'), at('priceOf'), at('renamed')].map((l) => l.trim().slice(0, 14))).toEqual(['replace(await ', 'if (cart.items', 'const count = ', 'const MAX_SAVE', 'replace(await ', 'if (!price) th', 'items     JSON']);
});

test('a review that is behind offers the next one, or the one there is', () => {
  const run = (id: string, reviewedSha: string) => ({ id, mode: 'review', reviewedSha, report: firstReview, source: { url: 'u' } }) as Run;
  const [old, now] = [run('old', 'before'), run('new', HEAD)];
  const says = (r: Run, runs: Run[]) => renderToStaticMarkup(<Moved run={r} pr={{ url: 'u', head: HEAD } as PrView} tota={{ runs } as Tota} onOpen={() => {}} />);
  expect(says(now, [now])).toBe('');
  expect(says(old, [old])).toContain('Review again');
  expect(says(old, [now, old])).toContain('Open the newer review');
});
