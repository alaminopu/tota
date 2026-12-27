import React, { useMemo, useRef, useState } from 'react';
import { ChevronRight } from 'lucide-react';
import { highlight, languageOf, type Token } from '../lib/highlight';
import { Tokens } from './Code';
import { Reveal } from './ui';
import type { FileChange } from '../lib/types';

interface Row {
  kind: 'add' | 'del' | 'ctx' | 'hunk' | 'note';
  text: string;
  oldNo?: number;
  newNo?: number;
}

/** Split a git diff into one list of rows per file, in git's order. */
export function parseDiff(diff: string): Row[][] {
  const files: Row[][] = [];
  let rows: Row[] | null = null;
  let inHunk = false;
  let a = 0;
  let b = 0;
  for (const line of diff.split('\n')) {
    if (line.startsWith('diff --git ')) {
      rows = [];
      files.push(rows);
      inHunk = false;
      continue;
    }
    if (!rows) continue;
    const hunk = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@ ?(.*)/.exec(line);
    if (hunk) {
      inHunk = true;
      a = Number(hunk[1]);
      b = Number(hunk[2]);
      // The first hunk needs no divider unless git names what it is in.
      if (hunk[3] || rows.some((r) => r.kind !== 'note')) rows.push({ kind: 'hunk', text: hunk[3] || '⋯' });
    } else if (!inHunk) {
      if (/^(Binary files|rename |old mode|new mode|similarity)/.test(line)) {
        rows.push({ kind: 'note', text: line });
      }
    } else if (line.startsWith('+')) rows.push({ kind: 'add', text: line.slice(1), newNo: b++ });
    else if (line.startsWith('-')) rows.push({ kind: 'del', text: line.slice(1), oldNo: a++ });
    else if (line.startsWith(' ')) rows.push({ kind: 'ctx', text: line.slice(1), oldNo: a++, newNo: b++ });
    else if (line) rows.push({ kind: 'note', text: line.replace(/^\\ /, '') });
  }
  return files;
}

/** Colors for each row. Both sides of a hunk are read as whole pieces, so a string or comment over several lines is right. */
export function colorRows(rows: Row[], language?: string): (Token[] | undefined)[] {
  const out: (Token[] | undefined)[] = rows.map(() => undefined);
  if (!language) return out;
  const flush = (side: number[]) => {
    const lines = highlight(side.map((i) => rows[i].text).join('\n'), language);
    side.forEach((row, i) => (out[row] = lines[i]));
  };
  let before: number[] = [];
  let after: number[] = [];
  const end = () => {
    if (before.length) flush(before);
    if (after.length) flush(after);
    before = [];
    after = [];
  };
  rows.forEach((r, i) => {
    if (r.kind === 'hunk') end();
    if (r.kind === 'ctx' || r.kind === 'del') before.push(i);
    if (r.kind === 'ctx' || r.kind === 'add') after.push(i);
  });
  end();
  return out;
}

const NAMES: Record<string, string> = { A: 'new', D: 'deleted', R: 'renamed', M: '' };
const LIMIT = 400;

export default function Diff({ diff, files }: { diff: string; files: FileChange[] }) {
  const parsed = useMemo(() => parseDiff(diff), [diff]);
  return (
    <div className="diff">
      {files.map((f, i) => (
        <DiffFile key={f.path} file={f} rows={parsed[i] ?? []} open={files.length <= 12} />
      ))}
    </div>
  );
}

const DiffFile = React.memo(function DiffFile({ file, rows, open }: { file: FileChange; rows: Row[]; open: boolean }) {
  const [shown, setShown] = useState(open);
  const [all, setAll] = useState(false);
  const visible = useMemo(() => (all ? rows : rows.slice(0, LIMIT)), [all, rows]);
  // Kept once opened, so the rows stay colored while they fold away.
  const seen = useRef(false);
  if (shown) seen.current = true;
  const colors = useMemo(() => (seen.current ? colorRows(visible, languageOf(file.path)) : []), [shown, visible, file.path]);
  const slash = file.path.lastIndexOf('/') + 1;
  return (
    <section className="diff-file">
      <button className="diff-head" aria-expanded={shown} onClick={() => setShown(!shown)}>
        <ChevronRight size={14} className={`chev ${shown ? 'open' : ''}`} />
        <span className="diff-path">
          <span className="dim">{file.path.slice(0, slash)}</span>
          {file.path.slice(slash)}
        </span>
        {NAMES[file.status] && <span className="tag">{NAMES[file.status]}</span>}
        <span className="plus">+{file.additions}</span>
        <span className="minus">−{file.deletions}</span>
      </button>
      <Reveal open={shown}>
        <div className="diff-body">
          <div className="diff-rows">
            {visible.map((r, i) => (
              <div key={i} className={`row ${r.kind}`}>
                <span className="no">{r.oldNo}</span>
                <span className="no">{r.newNo}</span>
                <span className="code">{colors[i]?.length ? <Tokens line={colors[i]} /> : r.text || ' '}</span>
              </div>
            ))}
            {rows.length === 0 && <div className="diff-empty">No text changes to show.</div>}
          </div>
          {rows.length > visible.length && (
            <button className="diff-more" onClick={() => setAll(true)}>
              Show {rows.length - visible.length} more lines
            </button>
          )}
        </div>
      </Reveal>
    </section>
  );
});
