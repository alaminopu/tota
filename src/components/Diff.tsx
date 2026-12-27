import React, { useEffect, useMemo, useRef, useState } from 'react';
import { ChevronRight, FileText, UnfoldVertical } from 'lucide-react';
import { canComment } from '../lib/comments';
import { highlight, languageOf, type Token } from '../lib/highlight';
import { Tokens } from './Code';
import { Reveal, still } from './ui';
import { errorText } from '../lib/api';
import type { FileChange } from '../lib/types';

export interface Row {
  kind: 'add' | 'del' | 'ctx' | 'hunk' | 'note';
  text: string;
  oldNo?: number;
  newNo?: number;
  /** On a hunk: the lines it starts at, before and after the change. */
  from?: [number, number];
  /** On a hunk: which one it is in the file, and the unchanged lines still hidden above it. */
  hunk?: number;
  hidden?: number;
  /** Unfolded, so not part of the diff itself. */
  extra?: boolean;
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
    const hunk = /^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@ ?(.*)/.exec(line);
    if (hunk) {
      inHunk = true;
      // A side without lines names the line before it.
      a = Number(hunk[1]) + (hunk[2] === '0' ? 1 : 0);
      b = Number(hunk[3]) + (hunk[4] === '0' ? 1 : 0);
      rows.push({ kind: 'hunk', text: hunk[5], from: [a, b] });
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

/** How many unchanged lines were asked for, by hunk. TAIL is what follows the last one. */
export type Unfolded = Record<number, number>;
export const TAIL = -1;

/** Adds the unchanged lines that were asked for. `lines` is the whole file after the change. */
export function unfold(rows: Row[], shown: Unfolded, lines: string[] | null): Row[] {
  const out: Row[] = [];
  // The line that comes next, before and after the change.
  let old = 1;
  let next = 1;
  let hunk = 0;
  const add = (from: number, to: number, shift: number) => {
    for (let n = from; n < to; n++) out.push({ kind: 'ctx', text: lines![n - 1] ?? '', oldNo: n + shift, newNo: n, extra: true });
  };
  for (const r of rows) {
    if (r.kind === 'hunk' && r.from) {
      const [a, b] = r.from;
      const gap = Math.max(0, b - next);
      const n = lines ? Math.min(gap, shown[hunk] ?? 0) : 0;
      if (gap > n || (gap === 0 && r.text)) out.push({ ...r, hunk, hidden: gap - n });
      add(b - n, b, a - b);
      old = a;
      next = b;
      hunk++;
      continue;
    }
    out.push(r);
    if (r.newNo) next = r.newNo + 1;
    if (r.oldNo) old = r.oldNo + 1;
  }
  if (lines && shown[TAIL]) add(next, Math.min(lines.length + 1, next + shown[TAIL]), old - next);
  return out;
}

/** What to unfold so that `line` shows, or nothing if it already does. */
export function reach(rows: Row[], line: number): Unfolded {
  let next = 1;
  let hunk = 0;
  for (const r of rows) {
    if (r.newNo === line) return {};
    if (r.from) {
      if (line >= next && line < r.from[1]) return { [hunk]: r.from[1] - Math.max(next, line - 4) };
      next = r.from[1];
      hunk++;
    }
    if (r.newNo) next = r.newNo + 1;
  }
  return line >= next ? { [TAIL]: line - next + 5 } : {};
}

/** Something to say about a line, shown under it. */
export interface Note {
  key?: string;
  path: string;
  line?: number | null;
  /** Left out, it is about the file after the change. */
  side?: 'RIGHT' | 'LEFT';
  body: React.ReactNode;
}
/** Where to go. `n` makes asking for the same place again count. */
export interface Focus {
  path: string;
  line?: number | null;
  n: number;
}

const NAMES: Record<string, string> = { A: 'new', D: 'deleted', R: 'renamed', M: '' };
const LIMIT = 400;
/** Lines to unfold at a time; a gap not much larger opens whole. */
const STEP = 30;

export default function Diff({
  diff,
  files,
  read,
  onOpen,
  notes = [],
  focus,
  onComment,
}: {
  diff: string;
  files: FileChange[];
  /** A whole file after the change, for the lines a diff leaves out. */
  read?: (path: string) => Promise<string>;
  onOpen?: (path: string) => void;
  notes?: Note[];
  focus?: Focus | null;
  /** Makes the line numbers buttons to write about a line. */
  onComment?: (path: string, row: Row) => void;
}) {
  const parsed = useMemo(() => parseDiff(diff), [diff]);
  return (
    <div className="diff">
      {files.map((f, i) => (
        <DiffFile
          key={f.path}
          file={f}
          rows={parsed[i] ?? NONE}
          open={files.length <= 12}
          read={f.status === 'D' ? undefined : read}
          onOpen={f.status === 'D' ? undefined : onOpen}
          notes={notes.filter((n) => n.path === f.path)}
          focus={focus?.path === f.path ? focus : null}
          onComment={onComment}
        />
      ))}
    </div>
  );
}
const NONE: Row[] = [];

function DiffFile({ file, rows, open, read, onOpen, notes, focus, onComment }: { onComment?: (path: string, row: Row) => void; file: FileChange; rows: Row[]; open: boolean; read?: (path: string) => Promise<string>; onOpen?: (path: string) => void; notes: Note[]; focus: Focus | null }) {
  const [shown, setShown] = useState(open || notes.length > 0);
  const [all, setAll] = useState(false);
  const [lines, setLines] = useState<string[] | null>(null);
  const [more, setMore] = useState<Unfolded>({});
  const [failed, setFailed] = useState('');
  const box = useRef<HTMLElement>(null);

  // The file changed under us, so what was unfolded is no longer right.
  const from = useRef(rows);
  if (from.current !== rows) {
    from.current = rows;
    setLines(null);
    setMore({});
  }

  const full = useMemo(() => unfold(rows, more, lines), [rows, more, lines]);
  const visible = useMemo(() => (all ? full : full.slice(0, LIMIT)), [all, full]);
  // Kept once opened, so the rows stay colored while they fold away.
  const seen = useRef(false);
  if (shown) seen.current = true;
  const colors = useMemo(() => (seen.current ? colorRows(visible, languageOf(file.path)) : []), [shown, visible, file.path]);

  const reveal = async (want: Unfolded) => {
    if (!read) return;
    try {
      if (!lines) {
        const text = await read(file.path);
        setLines(text.replace(/\n$/, '').split('\n'));
      }
      setMore((m) => Object.entries(want).reduce((o, [k, n]) => ({ ...o, [k]: Math.max(o[Number(k)] ?? 0, n) }), m));
      setFailed('');
    } catch (e) {
      setFailed(errorText(e));
    }
  };

  const go = (line?: number | null) => {
    const wait = shown ? 40 : 300;
    setShown(true);
    const show = () =>
      window.setTimeout(() => {
        const row = line ? box.current?.querySelector<HTMLElement>(`[data-line="${line}"]`) : null;
        (row ?? box.current)?.scrollIntoView({ block: row ? 'center' : 'start', behavior: still() ? 'auto' : 'smooth' });
        if (!row) return;
        row.classList.remove('found');
        void row.offsetWidth;
        row.classList.add('found');
      }, wait);
    if (!line) return void show();
    const want = reach(rows, line);
    setAll(true);
    if (Object.keys(want).length === 0) show();
    else void reveal(want).then(show);
  };
  useEffect(() => {
    if (focus) go(focus.line);
  }, [focus?.n]);

  const place = (r: Row) => (r.kind === 'del' ? `L${r.oldNo}` : `R${r.newNo}`);
  const under = (n: Note) => `${n.side === 'LEFT' ? 'L' : 'R'}${n.line}`;
  const at = new Set(visible.map(place));
  const above = notes.filter((n) => !n.line || !at.has(under(n)));
  // One stop for Tab in each file. The arrow keys go from line to line.
  const first = onComment ? visible.findIndex(canComment) : -1;
  const slash = file.path.lastIndexOf('/') + 1;
  const last = visible.length === full.length && rows.some((r) => r.from && r.from[1] > 0) && file.status !== 'A';
  const end = lines && Math.max(0, ...full.map((r) => r.newNo ?? 0)) >= lines.length;
  const unfoldAt = (hunk: number, hidden: number) => void reveal({ [hunk]: (more[hunk] ?? 0) + (hidden <= STEP * 1.5 ? hidden : STEP) });

  return (
    <section className="diff-file" ref={box}>
      <div className="diff-head">
        <button className="diff-toggle" aria-expanded={shown} onClick={() => setShown(!shown)}>
          <ChevronRight size={14} className={`chev ${shown ? 'open' : ''}`} />
          <span className="diff-path" title={file.path}>
            <span className="dim">{file.path.slice(0, slash)}</span>
            {file.path.slice(slash)}
          </span>
          {notes.length > 0 && <span className="count">{notes.length}</span>}
          {NAMES[file.status] && <span className="tag">{NAMES[file.status]}</span>}
          <span className="plus">+{file.additions}</span>
          <span className="minus">−{file.deletions}</span>
        </button>
        {onOpen && (
          <button className="diff-open" aria-label={`Show the whole file ${file.path}`} title="Show the whole file" onClick={() => onOpen(file.path)}>
            <FileText size={14} />
          </button>
        )}
      </div>
      <Reveal open={shown}>
        <div className="diff-body">
          {failed && <div className="diff-empty minus">{failed}</div>}
          {above.map((n, i) => (
            <div key={n.key ?? i} className="diff-note">
              {n.line && read && (
                <button className="link-btn" onClick={() => go(n.line)}>
                  Go to line {n.line}
                </button>
              )}
              {n.body}
            </div>
          ))}
          <div
            className={`diff-rows ${onComment ? 'can-comment' : ''}`}
            onKeyDown={(e) => {
              const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
              const here = e.target as HTMLElement;
              if (!step || !here.matches('button.no')) return;
              e.preventDefault();
              const all = [...e.currentTarget.querySelectorAll<HTMLElement>('button.no')];
              all[all.indexOf(here) + step]?.focus();
            }}
          >
            {visible.map((r, i) =>
              r.kind === 'hunk' ? (
                (read && r.hidden) || r.text || i > 0 ? (
                  <div key={`h${r.hunk}`} className="row hunk">
                    {read && r.hidden ? (
                      <button className="unfold" title="Show the lines in between" onClick={() => unfoldAt(r.hunk!, r.hidden!)}>
                        <UnfoldVertical size={12} />
                        {r.hidden} {r.hidden === 1 ? 'line' : 'lines'}
                      </button>
                    ) : (
                      <span className="no wide">⋯</span>
                    )}
                    <span className="code">{r.text}</span>
                  </div>
                ) : null
              ) : (
                <React.Fragment key={i}>
                  <div className={`row ${r.kind}`} data-line={r.newNo}>
                    {[r.oldNo, r.newNo].map((no, side) =>
                      // The number you see is the one to press: a removed line has only its old one.
                      onComment && canComment(r) && side === (r.kind === 'del' ? 0 : 1) ? (
                        <button key={side} className="no" tabIndex={i === first ? 0 : -1} aria-label={`Comment on ${r.kind === 'del' ? 'removed ' : ''}line ${no}`} onClick={() => onComment(file.path, r)}>
                          {no}
                        </button>
                      ) : (
                        <span key={side} className="no">
                          {no}
                        </span>
                      ),
                    )}
                    <span className="code">{colors[i]?.length ? <Tokens line={colors[i]!} /> : r.text || ' '}</span>
                  </div>
                  {r.kind !== 'note' &&
                    notes.filter((n) => n.line && under(n) === place(r)).map((n, k) => (
                      <div key={n.key ?? k} className="diff-note">
                        {n.body}
                      </div>
                    ))}
                </React.Fragment>
              ),
            )}
            {rows.length === 0 && <div className="diff-empty">No text changes to show.</div>}
          </div>
          {full.length > visible.length && (
            <button className="diff-more" onClick={() => setAll(true)}>
              Show {full.length - visible.length} more lines
            </button>
          )}
          {read && last && !end && (
            <button className="diff-more" onClick={() => void reveal({ [TAIL]: (more[TAIL] ?? 0) + STEP })}>
              <UnfoldVertical size={12} /> Show what follows
            </button>
          )}
        </div>
      </Reveal>
    </section>
  );
}
