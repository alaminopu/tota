import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { ArrowLeft, ArrowRight, ExternalLink, GitPullRequest, RefreshCw, SearchCheck } from 'lucide-react';
import type { FileChange, Finding, PrView, Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api, errorText } from '../lib/api';
import { baseName, plural } from '../lib/format';
import { fileLink, findFile, isPr, reviewOf } from '../lib/pr';
import CodeFile, { type OpenFile } from './CodeFile';
import Diff, { type Focus, type Note } from './Diff';
import { FindingNote } from './Report';
import { Empty, Md, openLink, Reveal } from './ui';

/** A pull request from GitHub, read when it is first needed and again on request. */
export function usePr(url: string | null | undefined, workspace: string) {
  const [pr, setPr] = useState<PrView | null>(null);
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(false);
  const turn = useRef(0);
  const load = useCallback(async () => {
    if (!isPr(url)) return;
    const mine = ++turn.current;
    setLoading(true);
    try {
      const got = await api.pr(workspace, url);
      if (mine === turn.current) {
        setPr(got);
        setError('');
      }
    } catch (e) {
      if (mine === turn.current) setError(errorText(e));
    }
    if (mine === turn.current) setLoading(false);
  }, [url, workspace]);
  useEffect(() => {
    void load();
    return () => void turn.current++;
  }, [load]);
  return { pr, error, loading, load };
}
export type Pr = ReturnType<typeof usePr>;

/** What a pull request changes, with findings next to the code they are about. */
export function PrChanges({ from, workspace, findings = [], readAt, focus }: { from: Pr; workspace: string; findings?: Finding[]; readAt?: string | null; focus?: Focus | null }) {
  const { pr, error, loading, load } = from;
  const [file, setFile] = useState<OpenFile | null>(null);
  const [jump, setJump] = useState<Focus | null>(null);
  // One download per file, however often it is asked for.
  const files = useRef(new Map<string, Promise<string>>());
  const read = useCallback(
    (path: string) => {
      const key = `${pr!.head}:${path}`;
      const known = files.current.get(key);
      if (known) return known;
      const got = api.prFile(workspace, pr!.url, pr!.head, path);
      files.current.set(key, got);
      got.catch(() => files.current.delete(key));
      return got;
    },
    [pr, workspace],
  );

  const go = (path: string, line?: number | null) => {
    const f = pr && findFile(pr.files, path);
    if (f && f.status !== 'D') setJump({ path: f.path, line, n: Date.now() });
    else if (f) setJump({ path: f.path, n: Date.now() });
    else setFile({ path: path.replace(/^(?:\.\/|\/)+/, ''), line });
  };
  useEffect(() => {
    if (pr && focus) go(focus.path, focus.line);
  }, [pr, focus?.n]);

  const { notes, elsewhere } = useMemo(() => {
    const notes: Note[] = [];
    const elsewhere: Finding[] = [];
    for (const f of findings) {
      const at = pr && f.file ? findFile(pr.files, f.file) : undefined;
      if (at) notes.push({ path: at.path, line: f.line, body: <FindingNote f={f} /> });
      else if (f.file) elsewhere.push(f);
    }
    return { notes, elsewhere };
  }, [pr, findings]);

  if (!pr) {
    return error ? (
      <Empty title="Could not read the changes">
        <p>{error}</p>
        <button className="btn" disabled={loading} onClick={() => void load()}>
          Try again
        </button>
      </Empty>
    ) : (
      <PrLoading />
    );
  }
  const moved = !!readAt && readAt !== pr.head;
  const sum = (k: 'additions' | 'deletions') => pr.files.reduce((n, f) => n + f[k], 0);
  return (
    <div className="changes">
      {moved && (
        <div className="warn">New commits were pushed after this review, so a finding may be fixed already or point to the wrong line.</div>
      )}
      {error && <div className="warn">{error}</div>}
      <div className="pr-sum">
        <span>
          {plural(pr.files.length, 'file')} <span className="plus">+{sum('additions')}</span> <span className="minus">−{sum('deletions')}</span>
        </span>
        <button className="btn small" disabled={loading} onClick={() => void load()}>
          <RefreshCw size={12} className={loading ? 'spin' : ''} />
          Refresh
        </button>
      </div>
      {pr.files.length > 3 && <FileList files={pr.files} notes={notes} onGo={go} />}
      {elsewhere.length > 0 && (
        <div className="elsewhere">
          <h2>Found outside this change</h2>
          {elsewhere.map((f, i) => (
            <FindingNote key={i} f={f} onGo={go} />
          ))}
        </div>
      )}
      {pr.files.length === 0 ? <Empty title="This pull request changes no files" /> : <Diff diff={pr.diff} files={pr.files} read={read} notes={notes} focus={jump} onOpen={(path) => setFile({ path })} />}
      {file && <CodeFile file={file} read={read} link={fileLink(pr.url, pr.head)} onClose={() => setFile(null)} />}
    </div>
  );
}

const FEW = 8;
function FileList({ files, notes, onGo }: { files: FileChange[]; notes: Note[]; onGo: (path: string) => void }) {
  const [all, setAll] = useState(false);
  return (
    <div className="file-list">
      {(all ? files : files.slice(0, FEW)).map((f) => {
        const n = notes.filter((x) => x.path === f.path).length;
        return (
          <button key={f.path} onClick={() => onGo(f.path)} title={f.path}>
            <span className={`file-kind ${f.status}`} />
            <span className="mono">
              <bdi>{f.path}</bdi>
            </span>
            {n > 0 && <span className="count">{n}</span>}
            <span className="plus">+{f.additions}</span>
            <span className="minus">−{f.deletions}</span>
          </button>
        );
      })}
      {files.length > FEW && (
        <button className="show-more" onClick={() => setAll(!all)}>
          {all ? 'Show fewer' : `Show ${files.length - FEW} more`}
        </button>
      )}
    </div>
  );
}

const PrLoading = () => (
  <div className="ghosts" role="status" aria-label="Loading the changes">
    <span />
    <span />
    <span />
  </div>
);

export interface PrPageOf {
  url: string;
  workspace: string;
  title: string;
  label: string;
  /** Starts the review. */
  start: () => Promise<Run>;
}

/** A pull request to read before, or instead of, handing it to an agent. */
export default function PullRequest({ of, tota, onBack, onOpen }: { of: PrPageOf; tota: Tota; onBack: () => void; onOpen: (id: string) => void }) {
  const from = usePr(of.url, of.workspace);
  const [busy, setBusy] = useState(false);
  const { pr } = from;
  const run = reviewOf(tota.runs, of.url);
  const review = async () => {
    setBusy(true);
    await tota.attempt(async () => onOpen((await of.start()).id));
    setBusy(false);
  };
  const state = pr && (pr.state === 'MERGED' ? ['Merged', 'violet'] : pr.state === 'CLOSED' ? ['Closed', 'coral'] : pr.isDraft ? ['Draft', ''] : ['Open', 'sage']);
  return (
    <section className="run-view">
      <header className="run-head">
        <button className="btn icon" aria-label="Back" onClick={onBack}>
          <ArrowLeft size={15} />
        </button>
        <div className="run-head-text">
          <h1>{pr?.title ?? of.title}</h1>
          <p>
            {[of.label, pr?.author, baseName(of.workspace)].filter(Boolean).join(' · ')}
            {pr && (
              <span className="pr-way">
                <span className="mono">{pr.branch}</span>
                <ArrowRight size={11} />
                <span className="mono">{pr.base}</span>
              </span>
            )}
          </p>
        </div>
        {state && (
          <span className={`tag ${state[1]}`}>
            <GitPullRequest size={12} />
            <span>{state[0]}</span>
          </span>
        )}
        <button className="btn" onClick={() => openLink(of.url)}>
          GitHub
          <ExternalLink size={13} />
        </button>
        {run ? (
          <button className="btn" onClick={() => onOpen(run.id)}>
            {run.report ? 'Open review' : 'Open task'}
          </button>
        ) : (
          <button className="btn primary" disabled={busy} onClick={() => void review()}>
            <SearchCheck size={14} />
            {busy ? 'Starting…' : 'Review'}
          </button>
        )}
      </header>
      {pr?.body.trim() && <Description text={pr.body} />}
      <PrChanges from={from} workspace={of.workspace} findings={run?.report?.findings} readAt={run?.report ? run.reviewedSha : null} />
    </section>
  );
}

function Description({ text }: { text: string }) {
  const long = text.length > 420 || text.split('\n').length > 7;
  const [open, setOpen] = useState(!long);
  return (
    <div className="pr-body">
      {!open && (
        <div className="pr-body-cut">
          <Md text={text} />
        </div>
      )}
      <Reveal open={open}>
        <Md text={text} />
      </Reveal>
      {long && (
        <button className="link-btn" aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? 'Show less' : 'Show the whole description'}
        </button>
      )}
    </div>
  );
}
