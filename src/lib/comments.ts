import { useEffect, useMemo, useState } from 'react';
import type { Row } from '../components/Diff';
import type { PrView } from './types';

/** Something you wrote about a line, not posted yet. */
export interface Draft {
  id: string;
  path: string;
  /** RIGHT is the file after the change, LEFT is before it. */
  side: 'RIGHT' | 'LEFT';
  line: number;
  /** The code on that line, to find it again after new commits. */
  code: string;
  body: string;
  /** Still being written. */
  open?: boolean;
  /** What it said before this edit, for Cancel. */
  was?: string;
  /** The commit the line number is from. */
  sha: string;
}

export const sideOf = (r: Row): Draft['side'] => (r.kind === 'del' ? 'LEFT' : 'RIGHT');
export const lineOf = (r: Row) => (r.kind === 'del' ? r.oldNo : r.newNo);
/** GitHub takes comments only on lines the diff itself shows. */
export const canComment = (r: Row) => !r.extra && (r.kind === 'add' || r.kind === 'del' || r.kind === 'ctx');

/**
 * Where drafts belong in the changes as they are now. After new commits a line can have moved, so the nearest one
 * with the same code is used. Drafts whose line is gone are kept apart instead of landing on the wrong one.
 */
export function settle(drafts: Draft[], sha: string, rowsOf: (path: string) => Row[] | undefined): { placed: Draft[]; lost: Draft[] } {
  const placed: Draft[] = [];
  const lost: Draft[] = [];
  for (const d of drafts) {
    if (d.sha === sha) {
      placed.push(d);
      continue;
    }
    const same = (rowsOf(d.path) ?? []).filter((r) => canComment(r) && sideOf(r) === d.side && r.text === d.code);
    const near = same.sort((a, b) => Math.abs(lineOf(a)! - d.line) - Math.abs(lineOf(b)! - d.line))[0];
    // Lines like a lone bracket are everywhere, so far away it is likely another one.
    if (near && (d.code.trim().length > 3 || Math.abs(lineOf(near)! - d.line) < 5)) placed.push({ ...d, line: lineOf(near)!, sha });
    else lost.push(d);
  }
  return { placed, lost };
}

const KEY = 'tota:comments:';
const read = (url: string): Draft[] => {
  try {
    const got = JSON.parse(localStorage.getItem(KEY + url) ?? '[]');
    return Array.isArray(got) ? got : [];
  } catch {
    return [];
  }
};
const write = (url: string, drafts: Draft[]) => (drafts.length ? localStorage.setItem(KEY + url, JSON.stringify(drafts)) : localStorage.removeItem(KEY + url));

/** Your unposted comments on a pull request. Saved as you type, so closing the page or the app loses nothing. */
export function useComments(url: string | null | undefined, pr: PrView | null, rowsOf: (path: string) => Row[] | undefined) {
  const [all, setAll] = useState<Draft[]>(() => (url ? read(url) : []));
  useEffect(() => setAll(url ? read(url) : []), [url]);
  const change = (f: (drafts: Draft[]) => Draft[]) => {
    if (!url) return;
    const next = f(read(url));
    write(url, next);
    setAll(next);
  };
  const { placed, lost } = useMemo(() => (pr ? settle(all, pr.head, rowsOf) : { placed: all, lost: [] }), [all, pr, rowsOf]);
  return {
    placed,
    lost,
    /** What would be posted. */
    ready: placed.filter((d) => d.body.trim()),
    add: (path: string, row: Row, body = '') =>
      change((l) => {
        const at = { path, side: sideOf(row), line: lineOf(row)! };
        // One that is still empty is moved, not added to.
        const rest = l.filter((d) => d.body.trim() || !d.open);
        return [...rest, { ...at, id: `${Date.now()}-${rest.length}`, code: row.text, body, open: true, sha: pr!.head }];
      }),
    // The place is saved with the text, because the line may have moved since.
    update: (d: Draft, to: Partial<Draft>) => change((l) => l.map((x) => (x.id === d.id ? { ...d, ...to } : x))),
    remove: (ids: string[]) => change((l) => l.filter((d) => !ids.includes(d.id))),
  };
}
export type Comments = ReturnType<typeof useComments>;
