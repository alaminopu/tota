import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { ArrowLeft, ArrowRight, ExternalLink, Folder, GitMerge, GitPullRequest, GitPullRequestClosed, GitPullRequestDraft, History, RefreshCw, Presentation, SearchCheck, User } from 'lucide-react';
import type { FileChange, Finding, Proposal, PrView, Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api, errorText } from '../lib/api';
import { canComment, useComments, type Draft } from '../lib/comments';
import { baseName, isActive, plural } from '../lib/format';
import { explainRequest, reviewRequest } from '../lib/inbox';
import { fileLink, findFile, hostOf, isMr, isPr, explainedBy, reviewOf } from '../lib/pr';
import CodeFile, { type OpenFile } from './CodeFile';
import Diff, { parseDiff, type Focus, type Note, type Row } from './Diff';
import Logo from './Logo';
import { Act, Bit, Bits } from './marks';
import LineComment, { ReviewBar } from './LineComment';
import { asComment, FindingNote, stillThere } from './Report';
import { Empty, Md, openLink, Reveal } from './ui';

/** A pull request from GitHub or GitLab, read when it is first needed and again on request. */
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
  const rowsOf = useMemo(() => {
    const rows = pr ? parseDiff(pr.diff) : [];
    const by = new Map(pr?.files.map((f, i) => [f.path, rows[i] ?? []]));
    return (path: string): Row[] | undefined => by.get(path);
  }, [pr]);
  const comments = useComments(isPr(url) ? url : null, pr, rowsOf);
  return { pr, error, loading, load, rowsOf, comments };
}
export type Pr = ReturnType<typeof usePr>;

/** Posts your comments and `body` as one review. `draft` is the review `run` wrote, if `body` came from it, and `aside` if it did not. */
export async function postReview(from: Pr, tota: Tota, workspace: string, body: string, run?: Run, draft?: string, aside?: string): Promise<boolean> {
  const { pr, comments } = from;
  if (!pr) {
    tota.say(from.error || 'The pull request is still loading. Try again in a moment.', true);
    return false;
  }
  const sent = comments.ready;
  const ok = await tota.attempt(
    () => api.postPrReview({ workspace, url: pr.url, sha: pr.head, body, comments: sent.map(({ path, line, side, body }) => ({ path, line, side, body })), run: run?.id, proposal: draft }),
    'Review posted',
  );
  if (ok) comments.remove(sent.map((d) => d.id));
  if (ok && run && aside) await tota.attempt(() => api.dismissProposal(run.id, aside));
  return ok;
}

/** The review a task wrote and nobody has sent yet. */
export const readyReview = (run?: Run): Proposal | undefined => (run && !isActive(run.status) ? run.proposals?.find((p) => p.kind === 'pr_review' && p.state === 'ready') : undefined);

/** Says that a review is no longer about the newest commit, and offers the next one. */
export function Moved({ run, pr, tota, onOpen }: { run: Run; pr: PrView | null; tota: Tota; onOpen?: (id: string) => void }) {
  const [busy, setBusy] = useState(false);
  if (!pr || !run.report || !run.reviewedSha || run.reviewedSha === pr.head) return null;
  const newest = reviewOf(tota.runs, run.source?.url ?? pr.url);
  const newer = newest && newest.id !== run.id ? newest : null;
  const again = async () => {
    if (newer) return onOpen?.(newer.id);
    setBusy(true);
    // From Today it runs the way the project's settings say.
    const item = tota.desk?.items.find((i) => i.kind === 'review' && i.url === pr.url);
    await tota.attempt(async () => onOpen?.((await (item ? api.startDeskItem(item.key) : api.start({ ...reviewRequest(String(pr.number), pr.title, pr.url), workspace: run.workspace }))).id));
    setBusy(false);
  };
  return (
    <div className="warn">
      <span>New commits were pushed after this review, so a finding may be fixed already or point to the wrong line.</span>
      {onOpen && (
        <button className="btn" disabled={busy} title={newer ? undefined : 'A new review goes through every finding and open comment, and says what became of it'} onClick={() => void again()}>
          {newer ? 'Open the newer review' : busy ? 'Starting…' : 'Review again'}
        </button>
      )}
    </div>
  );
}

/** What a pull request changes, with findings next to the code they are about. */
export function PrChanges({ from, tota, workspace, run, label, focus, onAsk, onOpen }: { onOpen?: (id: string) => void; from: Pr; tota: Tota; workspace: string; run?: Run; label: string; focus?: Focus | null; onAsk?: (d: Draft) => Promise<boolean> }) {
  const { pr, error, loading, load, rowsOf, comments } = from;
  const report = run && !isActive(run.status) ? run.report : null;
  const findings = useMemo(() => (report ? [...stillThere(report), ...report.findings] : NONE), [report]);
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
      const row = at && f.line ? rowsOf(at.path)?.find((r) => r.newNo === f.line && canComment(r)) : undefined;
      if (at) notes.push({ path: at.path, line: f.line, body: <FindingNote f={f} onUse={row && (() => comments.add(at.path, row, asComment(f)))} /> });
      else if (f.file) elsewhere.push(f);
    }
    for (const d of comments.placed) notes.push({ key: d.id, path: d.path, line: d.line, side: d.side, body: <LineComment draft={d} comments={comments} onAsk={onAsk} /> });
    return { notes, elsewhere };
  }, [pr, findings, comments, onAsk]);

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
  const sum = (k: 'additions' | 'deletions') => pr.files.reduce((n, f) => n + f[k], 0);
  return (
    <div className="changes">
      {report && <Moved run={run!} pr={pr} tota={tota} onOpen={onOpen} />}
      {error && <div className="warn">{error}</div>}
      <div className="pr-sum">
        <span>
          {plural(pr.files.length, 'file')} <span className="plus">+{sum('additions')}</span> <span className="minus">−{sum('deletions')}</span>
        </span>
        <Act icon={RefreshCw} spin={loading} name="Refresh" disabled={loading} onClick={() => void load()} />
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
      {comments.lost.length > 0 && (
        <div className="elsewhere">
          <h2>The code these comments were about is gone</h2>
          {comments.lost.map((d) => (
            <div key={d.id} className="note-card mine">
              <div className="note-text">
                <span className="mono dim">{d.path}</span>
                <pre className="lost-code">{d.code}</pre>
                <Md text={d.body} />
                <div className="note-foot">
                  <span className="dim">Won’t be posted</span>
                  <button className="link-btn" onClick={() => comments.remove([d.id])}>
                    Delete
                  </button>
                </div>
              </div>
            </div>
          ))}
        </div>
      )}
      {pr.files.length === 0 ? <Empty title="This pull request changes no files" /> : <Diff diff={pr.diff} files={pr.files} read={read} notes={notes} focus={jump} onOpen={(path) => setFile({ path })} onComment={(path, row) => comments.add(path, row)} />}
      <ReviewBar comments={comments} proposal={readyReview(run)} label={label} onPost={(body, draft, aside) => postReview(from, tota, workspace, body, run, draft, aside)} onShow={(d) => go(d.path, d.side === 'LEFT' ? null : d.line)} />
      {file && <CodeFile file={file} read={read} link={fileLink(pr.url, pr.head)} onClose={() => setFile(null)} />}
    </div>
  );
}

const NONE: Finding[] = [];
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
  const told = explainedBy(tota.runs, of.url);
  const explain = async () => {
    if (told) return onOpen(told.id);
    setBusy(true);
    const number = /(\d+)\/?$/.exec(of.url)?.[1] ?? '';
    await tota.attempt(async () => onOpen((await api.start({ ...explainRequest(number, pr?.title ?? of.title, of.url), workspace: of.workspace })).id));
    setBusy(false);
  };
  const state = pr && (pr.state === 'MERGED' ? (['Merged', 'violet', GitMerge] as const) : pr.state === 'CLOSED' ? (['Closed', 'coral', GitPullRequestClosed] as const) : pr.isDraft ? (['Draft', '', GitPullRequestDraft] as const) : (['Open', 'sage', GitPullRequest] as const));
  const StateIcon = state ? state[2] : GitPullRequest;
  return (
    <section className="run-view">
      <header className="run-head">
        <button className="btn icon" aria-label="Back" onClick={onBack}>
          <ArrowLeft size={15} />
        </button>
        <div className="run-head-text">
          <h1>{pr?.title ?? of.title}</h1>
          <div className="run-meta">
            <Bits>
              <Bit name="Number">{of.label}</Bit>
              {pr?.author && <Bit icon={User} name="Author">{pr.author}</Bit>}
              <Bit icon={Folder} name="Project">{baseName(of.workspace)}</Bit>
            </Bits>
            {pr && (
              <span className="pr-way">
                <span className="mono">{pr.branch}</span>
                <ArrowRight size={11} />
                <span className="mono">{pr.base}</span>
              </span>
            )}
          </div>
        </div>
        {state && (
          <span className={`tag mark ${state[1]}`}>
            <StateIcon size={14} />
            <span>{state[0]}</span>
          </span>
        )}
        <button className="btn" title={`Open on ${hostOf(of.url)}`} aria-label={`Open on ${hostOf(of.url)}`} onClick={() => openLink(of.url)}>
          <Logo id={isMr(of.url) ? 'gitlab' : 'github'} name={hostOf(of.url)} size={17} />
          <ExternalLink size={13} />
        </button>
        <button className="btn" disabled={busy} title={told ? 'Open the explanation' : 'An agent explains the change on a page with diagrams'} onClick={() => void explain()}>
          <Presentation size={14} className="ink-blue" />
          {told ? 'Explanation' : 'Explain'}
        </button>
        {run?.report && !isActive(run.status) && (
          <button className={`btn ${run.reviewedSha && pr && run.reviewedSha !== pr.head ? 'primary' : ''}`} disabled={busy} title="A new review goes through every finding and open comment, and says what became of it" onClick={() => void review()}>
            <History size={14} />
            {busy ? 'Starting…' : 'Review again'}
          </button>
        )}
        {run ? (
          <button className="btn" onClick={() => onOpen(run.id)}>
            <SearchCheck size={14} className="ink-sage" />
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
      <PrChanges from={from} tota={tota} workspace={of.workspace} run={run} label={of.label} />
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
