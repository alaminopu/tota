import React, { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { AlertTriangle, ArrowLeft, ArrowUp, Check, ChevronRight, CircleCheck, CircleDashed, CircleX, ClipboardCheck, Code2, Coins, Cpu, ExternalLink, Eye, FileDiff, FileDown, FlaskConicalOff, Folder, Footprints, GitBranch, GitMerge, GitPullRequest, GitPullRequestClosed, GitPullRequestDraft, HeartHandshake, Image, Images, Lightbulb, ListChecks, ListTree, MessageSquareWarning, MessagesSquare, Plug, Plus, Presentation, RefreshCw, Rocket, SearchCheck, ShieldCheck, Sparkles, Square, Terminal, ThumbsUp, type LucideIcon, Undo2, X } from 'lucide-react';
import { inLine } from '../lib/queue';
import { InQueue } from './Queue';
import type { Changes, FileChange, Message, PrTarget, Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { ONLY_PICTURES } from '../lib/pictures';
import { Sent } from './Pictures';
import { useMessages, useSeen } from '../lib/useTota';
import { api, errorText } from '../lib/api';
import { saysNo } from '../lib/steps';
import { agoShort, fullTime, baseName, shortNames, canEdit, isActive, kindOf, money, plural } from '../lib/format';
import { checksIn } from '../lib/checks';
import { languageOf } from '../lib/highlight';
import { isPull, quote } from '../lib/inbox';
import { hostOf, isMr, isPr } from '../lib/pr';
import type { Draft } from '../lib/comments';
import { Code } from './Code';
import Shot, { PickShot } from './Shot';
import CodeFile, { type OpenFile } from './CodeFile';
import Diff, { type Focus } from './Diff';
import GateCard from './GateCard';
import Logo from './Logo';
import { Act, Bit, Bits, Going, Lines, TOOL_ICONS, Under, type Tone } from './marks';
import ChangeCard from './ChangeCard';
import DayPlan from './DayPlan';
import { planIn } from '../lib/plan';
import Picker from './Picker';
import { modelOptions } from './ProjectSettings';
import ProposalCard from './ProposalCard';
import { Moved, PrChanges, postReview, usePr, type PrPageOf } from './PullRequest';
import ReportView, { openPoints } from './Report';
import Pages, { PageCard } from './Page';
import Parts, { PartsCard } from './Parts';
import { partsIn, type Ticks } from '../lib/parts';
import { isPage, pagesOf } from '../lib/page';
import { putAway } from './Today';
import { FlowBar, FlowMark, Goals, SAID } from './Flow';
import { flowOf, proofOf } from '../lib/flow';
import { FamilyTree, ThreadCard, threadOf } from './Family';
import { awaited, family } from '../lib/tasks';
import { Elapsed, Empty, Md, Menu, ModeIcon, openLink, Reveal, StatusTag, still, useMarker, type MenuItem } from './ui';

// It is large, and most visits don't need it.
const TaskTerminal = lazy(() => import('./Terminal'));

type Tab = 'report' | 'page' | 'parts' | 'chat' | 'changes' | 'term';

/** Whether this has scrolled out at the top of the page. */
function useScrolledPast(el: React.RefObject<HTMLElement | null>) {
  const [past, setPast] = useState(false);
  useEffect(() => {
    const seen = new IntersectionObserver(([e]) => setPast(!e.isIntersecting), { root: el.current!.closest('.scroll') });
    seen.observe(el.current!);
    return () => seen.disconnect();
  }, []);
  return past;
}

/** The task's name, its step and how to stop it, while the page is scrolled down to the newest. */
export function Pinned({ run, past, onStop }: { run: Run; past: boolean; onStop: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const steps = flowOf(run)?.steps ?? [];
  const now = steps.find((s) => s.state === 'now');
  return (
    <div className="pin" ref={box}>
      {past && (
        <div className="pin-bar">
          <button className="pin-title" title="Back to the top" onClick={() => box.current!.closest('.scroll')!.scrollTo({ top: 0, behavior: still() ? 'auto' : 'smooth' })}>
            <ArrowUp size={14} aria-hidden />
            <span>{run.title}</span>
          </button>
          {steps.length > 0 && (
            <span className="pin-steps" role="img" aria-label={steps.map((s) => `${s.name}: ${SAID[s.state]}`).join(', ')}>
              {steps.map((s) => <i key={s.id} className={s.state} title={s.name} />)}
            </span>
          )}
          {now && <span className="pin-now">{now.name}</span>}
          <StatusTag run={run} />
          {isActive(run.status) && (
            <button className="btn small no" onClick={onStop}>
              <Square size={10} fill="currentColor" />
              Stop
            </button>
          )}
        </div>
      )}
    </div>
  );
}

export default function RunView({
  run,
  tota,
  onBack,
  onStarted,
  onSub,
  onPr,
  onSettings,
}: {
  run: Run;
  tota: Tota;
  onBack: () => void;
  onStarted: (id: string) => void;
  /** Asks for a new thread below this one. */
  onSub: () => void;
  onPr: (pr: PrPageOf) => void;
  onSettings: () => void;
}) {
  const messages = useMessages(run.id);
  useSeen(run.status === 'error' && !run.seen ? [run.id] : []);
  const tabs = useMarker<HTMLDivElement>();
  const head = useRef<HTMLElement>(null);
  const past = useScrolledPast(head);
  const [tab, setTab] = useState<Tab>(run.status === 'review' ? 'changes' : run.report && !isActive(run.status) ? 'report' : run.parts?.some((p) => p.run) ? 'parts' : 'chat');
  const [ticks, setTicks] = useState<Ticks>({});
  const active = isActive(run.status);
  // A follow-up replaces the review, so the old one steps aside while it works.
  const report = active ? null : run.report;
  const pictures = report ? (messages ?? []).filter(isPicture).slice(-6) : [];
  const pages = useMemo(() => pagesOf(messages ?? []), [messages]);
  const [page, setPage] = useState<string | null>(null);
  const showPage = (m: Message) => {
    // One that was replaced since opens as what replaced it.
    setPage(pages.find((p) => p.text === m.text)?.id ?? null);
    setTab('page');
  };
  // A new page is what the user asked for, unless there is a result to decide about.
  const known = useRef<string | null | undefined>(undefined);
  const newest = messages && (pages[pages.length - 1]?.id ?? null);
  useEffect(() => {
    if (newest === null && !messages) return;
    if (newest && newest !== known.current && tab !== 'term' && tab !== 'parts' && run.status !== 'review' && !run.report) {
      setPage(newest);
      setTab('page');
    }
    known.current = newest;
  }, [newest]);
  const parent = tota.runs.find((r) => r.id === run.parent);
  const related = family(tota.runs, run.id).length > 1;
  const waits = active ? 0 : awaited(tota.runs, run.id).length;
  const hasTree = canEdit(run) && !!run.worktree;
  const hasFolder = run.outcome !== 'discarded';
  // A task that only reads a pull request shows that one's changes.
  const prUrl = !canEdit(run) && isPr(run.source?.url) ? run.source!.url : null;
  const pr = usePr(prUrl, run.workspace);
  const [focus, setFocus] = useState<Focus | null>(null);
  // The pull request form, which the button in the header opens too.
  const [prForm, setPrForm] = useState(false);
  const goTo = (path: string, line?: number | null) => {
    setTab('changes');
    setFocus({ path, line, n: Date.now() });
  };

  // Show the result when a run you are watching finishes.
  const before = useRef(run.status);
  // Someone who types in the terminal is not taken away from it.
  const tabNow = useRef(tab);
  tabNow.current = tab;
  useEffect(() => {
    if (before.current !== run.status) {
      setPrForm(false);
      if (tabNow.current === 'term') return void (before.current = run.status);
      if (run.status === 'review') setTab('changes');
      else if (isActive(run.status)) setTab((t) => (t === 'report' ? 'chat' : t));
      else if (run.report && isActive(before.current)) setTab('report');
    }
    before.current = run.status;
  }, [run.status, run.report]);

  const lastReply = useMemo(
    () => [...(messages ?? [])].reverse().find((m) => m.role === 'assistant' && m.text.trim())?.text ?? '',
    [messages],
  );

  const menu: MenuItem[] = [
    { label: 'Open in editor', icon: <Code2 size={14} />, run: () => void tota.attempt(() => api.open(run.id, 'editor')) },
    { label: 'Open in your terminal app', icon: <Terminal size={14} />, run: () => void tota.attempt(() => api.open(run.id, 'terminal')) },
    { label: 'Show folder', icon: <Folder size={14} />, run: () => void tota.attempt(() => api.open(run.id, 'folder')) },
  ];
  if (!active) {
    if (hasTree) {
      menu.push({
        label: 'Discard changes',
        icon: <Undo2 size={14} />,
        danger: true,
        confirm: 'Discard for good?',
        run: () => void tota.attempt(() => api.discard(run.id), 'Changes discarded'),
      });
    }
    menu.push(...putAway(run, tota, onBack));
  }

  // Comments on the code go out with the review they belong to.
  const written = prUrl ? pr.comments.ready.length : 0;
  const proposals =
    !active &&
    run.proposals?.map((p) => (
      <ProposalCard key={`${p.id}:${p.body}`} run={run} proposal={p} tota={tota} comments={p.kind === 'pr_review' ? written : 0} onPost={p.kind === 'pr_review' && written > 0 ? (body) => postReview(pr, tota, run.workspace, body, run, p.id) : undefined} />
    ));
  const ask = async (d: Draft) => {
    const ok = await tota.attempt(() => api.send(run.id, `${d.body.trim()}\n\nThis is about ${d.side === 'LEFT' ? 'removed line' : 'line'} ${d.line} of a file in the pull request.\n\n${quote('the pull request', `${d.path}\n${d.code}`)}`));
    if (ok) setTab('chat');
    return ok;
  };

  return (
    <section className="run-view">
      <Pinned run={run} past={past} onStop={() => void tota.attempt(() => api.stop(run.id))} />
      <header className="run-head" ref={head}>
        <button className="btn icon" aria-label="Back" onClick={onBack}>
          <ArrowLeft size={15} />
        </button>
        <ModeIcon mode={kindOf(run)} />
        <div className="run-head-text">
          <h1>{run.title}</h1>
          <Bits className="run-meta">
            {parent && <Under title={parent.title} onOpen={() => onStarted(parent.id)} />}
            <Bit icon={Folder} name="Project">{baseName(run.workspace)}</Bit>
            {run.autopilot && (run.autoHeld ? <Bit icon={Rocket} tone="amber" name="Autopilot goes on with your next message">Waits for you</Bit> : <Bit icon={Rocket} tone="violet" name="Autopilot" />)}
            {run.model && <Bit icon={Cpu} name={`Model: ${run.model}`}>{run.model.split('/').pop()}</Bit>}
            {run.steps > 0 && <Bit icon={Footprints} name={plural(run.steps, 'step')}>{run.steps}</Bit>}
            {run.costUsd > 0 && <Bit icon={Coins} name="Cost">{money(run.costUsd)}</Bit>}
          </Bits>
        </div>
        <StatusTag run={run} />
        {run.source?.url && (
          <button className="btn" onClick={() => openLink(run.source!.url!)}>
            <Logo id={run.source.kind} name={run.source.kind} size={17} />
            {run.source.label}
            <ExternalLink size={13} />
          </button>
        )}
        {active && (
          <button className="btn no" onClick={() => void tota.attempt(() => api.stop(run.id))}>
            <Square size={11} fill="currentColor" />
            Stop
          </button>
        )}
        {run.status === 'review' && tab !== 'changes' && (
          <button className="btn primary" onClick={() => { setPrForm(true); setTab('changes'); }}>
            <GitPullRequest size={14} />
            {run.pr?.state === 'OPEN' ? 'Update pull request' : 'Open pull request'}
          </button>
        )}
        <button className="btn" aria-label="Sub-thread" title="Sub-thread: work on something on the side, below this task" onClick={onSub}>
          <ListTree size={14} className="ink-violet" />
          <span className="if-room">Sub-thread</span>
        </button>
        <Menu items={menu} />
      </header>

      <FlowBar run={run} tota={tota} />

      {(hasFolder || report || prUrl || pages.length > 0 || !!run.parts?.length) && (
      <div className="tabs" role="tablist" ref={tabs}>
          {report && (
            <button role="tab" aria-selected={tab === 'report'} onClick={() => setTab('report')}>
              <SearchCheck size={14} className="ink-sage" />
              Review
              {openPoints(report) > 0 && <span className="count">{openPoints(report)}</span>}
            </button>
          )}
          {pages.length > 0 && (
            <button role="tab" aria-selected={tab === 'page'} onClick={() => setTab('page')}>
              <Presentation size={14} className="ink-blue" />
              {pages.length > 1 ? 'Pages' : 'Page'}
              {pages.length > 1 && <span className="count">{pages.length}</span>}
            </button>
          )}
          {!!run.parts?.length && (
            <button role="tab" aria-selected={tab === 'parts'} onClick={() => setTab('parts')}>
              <ListChecks size={14} className="ink-amber" />
              Parts
              <span className="count">{run.parts.length}</span>
            </button>
          )}
          <button role="tab" aria-selected={tab === 'chat'} onClick={() => setTab('chat')}>
            <MessagesSquare size={14} className="ink-violet" />
            Conversation
          </button>
          {(canEdit(run) || prUrl) && (
            <button role="tab" aria-selected={tab === 'changes'} onClick={() => { setFocus(null); setTab('changes'); }}>
              <FileDiff size={14} className="ink-blue" />
              Changes
              {(prUrl ? (pr.pr?.files.length ?? 0) : run.filesChanged) > 0 && <span className="count">{prUrl ? pr.pr!.files.length : run.filesChanged}</span>}
            </button>
          )}
          {hasFolder && (
            <button role="tab" aria-selected={tab === 'term'} onClick={() => setTab('term')}>
              <Terminal size={14} className="ink-amber" />
              Terminal
            </button>
          )}
      </div>
      )}

      {run.pr && <PrBar run={run} tota={tota} />}

      <div className={related ? 'run-body with-family' : 'run-body'}>
      <FamilyTree run={run} runs={tota.runs} onOpen={onStarted} />
      <div key={tab} className="tab-body">
      {tab === 'report' && report ? (
        <>
          {prUrl && <Moved run={run} pr={pr.pr} tota={tota} onOpen={onStarted} />}
          <ReportView report={report} onGo={prUrl ? goTo : undefined} pictures={pictures.length > 0 && pictures.map((m) => <Shot key={m.id} run={run.id} m={m} />)} />
          {proposals}
        </>
      ) : tab === 'parts' && run.parts?.length ? (
        <Parts run={run} tota={tota} ticks={ticks} setTicks={setTicks} onOpen={onStarted} />
      ) : tab === 'page' && pages.length > 0 ? (
        <>
          <Pages run={run.id} pages={pages} chosen={page} onChoose={setPage} onFix={active ? undefined : async (text) => (await tota.attempt(() => api.send(run.id, text))) && setTab('chat')} />
          <PartsCard run={run} runs={tota.runs} onOpen={() => setTab('parts')} />
        </>
      ) : tab === 'term' && hasFolder ? (
        <Suspense fallback={null}>
          <TaskTerminal run={run} tota={tota} />
        </Suspense>
      ) : tab === 'changes' && prUrl ? (
        <PrChanges from={pr} tota={tota} workspace={run.workspace} run={run} label={run.source!.label} focus={focus} onAsk={ask} onOpen={onStarted} />
      ) : tab === 'changes' && canEdit(run) ? (
        <ChangesTab run={run} tota={tota} messages={messages ?? []} form={prForm} setForm={setPrForm} />
      ) : (
        <>
          {messages === null ? null : <Transcript run={run} tota={tota} messages={messages} waits={waits} onPage={showPage} onParts={() => setTab('parts')} onOpen={onStarted} onPr={onPr} onSettings={onSettings} />}
          {run.gates.map((g) => (
            <GateCard key={g.id} run={run} gate={g} tota={tota} />
          ))}
          {proposals}
          {run.mode === 'review' && !run.report && !active && !run.outcome && lastReply && (canEdit(run) ? isPull(run.source?.kind) : run.status === 'done') && (
            <ReviewActions run={run} review={lastReply} tota={tota} onStarted={onStarted} />
          )}
          {run.status === 'review' && (
            <div className="line boxed">
              <Bits>
                <Bit icon={FileDiff} tone="blue" name="Changed files">{plural(run.filesChanged, 'changed file')}</Bit>
                <Lines add={run.additions} del={run.deletions} />
              </Bits>
              <button className="btn" onClick={() => setTab('changes')}>
                <SearchCheck size={14} className="ink-sage" />
                Review changes
              </button>
            </div>
          )}
        </>
      )}
      </div>
      </div>
    </section>
  );
}

function PrBar({ run, tota }: { run: Run; tota: Tota }) {
  const pr = run.pr!;
  const checks = { pass: [CircleCheck, 'sage', 'Checks passed'], fail: [CircleX, 'coral', 'Checks failed'], pending: [CircleDashed, 'amber', 'Checks running'], none: null }[pr.checks] as [LucideIcon, Tone, string] | null;
  const review = ({ APPROVED: [ThumbsUp, 'sage', 'Approved'], CHANGES_REQUESTED: [MessageSquareWarning, 'amber', 'Changes requested'], REVIEW_REQUIRED: [Eye, '', 'Awaiting review'] } as Record<string, [LucideIcon, Tone, string]>)[pr.review];
  const [Icon, tone, state]: [LucideIcon, Tone, string] =
    pr.state === 'MERGED' ? [GitMerge, 'violet', 'Merged'] : pr.state !== 'OPEN' ? [GitPullRequestClosed, 'coral', 'Closed'] : pr.isDraft ? [GitPullRequestDraft, '', 'Draft'] : [GitPullRequest, 'sage', 'Open'];
  const cared = !!run.care && !run.autoHeld;
  const watching = run.autopilot && !cared && !run.autoHeld && pr.state === 'OPEN' && (isActive(run.status) ? 'Autopilot is fixing it' : pr.checks !== 'pass' && 'Autopilot is watching');
  // What it waits for, or why it stopped.
  const watch = pr.state === 'OPEN' && (run.care || run.autopilot) ? (isActive(run.status) ? { text: 'Working on it.', trouble: false, at: 0 } : run.watch) : null;
  return (
    <div className="pr-card">
    <div className="line boxed">
      <span className="line-left">
        <span className={`tag mark ${tone}`} title={state}>
          <Icon size={14} />
          <span>{state}</span>
        </span>
        <strong title={isMr(pr.url) ? 'Merge request' : 'Pull request'}>{pr.number ? `${isMr(pr.url) ? '!' : '#'}${pr.number}` : isMr(pr.url) ? 'Merge request' : 'Pull request'}</strong>
        <Bits>
          {pr.state === 'OPEN' && checks && <Bit icon={checks[0]} tone={checks[1]} name={checks[2]} />}
          {pr.state === 'OPEN' && pr.conflicts && <Bit icon={AlertTriangle} tone="coral" name={`Conflicts with ${pr.base || 'the branch it goes to'}`}>Conflicts</Bit>}
          {review && <Bit icon={review[0]} tone={review[1]} name={review[2]} />}
          {watching && !watch && <Bit icon={Rocket} tone="violet" name={watching}>{watching}</Bit>}
        </Bits>
      </span>
      <span className="btns">
        {pr.state === 'OPEN' && canEdit(run) && !!run.worktree && (
          <button
            className={`btn care ${cared ? 'on' : ''}`}
            aria-pressed={cared}
            title={cared ? 'Tota fixes failing checks, settles conflicts, takes up review comments, pushes, and replies in your name. Reviewers resolve their comments. Click to stop' : 'Fix failing checks, settle conflicts and take up review comments until it is merged. Tota pushes and replies in your name. Reviewers resolve their comments'}
            onClick={() => void tota.attempt(() => api.lookAfter(run.id, !cared), cared ? 'Tota no longer looks after it' : 'Tota looks after it from here')}
          >
            <HeartHandshake size={14} />
            {cared ? 'Looking after it' : 'Look after it'}
          </button>
        )}
        <Act icon={RefreshCw} name="Refresh" onClick={() => void tota.attempt(() => api.refreshPrs(), 'Status updated')} />
        <button className="btn" title={`Open on ${hostOf(pr.url)}`} onClick={() => openLink(pr.url)}>
          <Logo id={isMr(pr.url) ? 'gitlab' : 'github'} name={hostOf(pr.url)} size={17} />
          <ExternalLink size={13} />
        </button>
      </span>
    </div>
      {watch && (
        <div className={`pr-watch ${watch.trouble ? 'trouble' : ''}`} role="status">
          {watch.trouble ? <AlertTriangle size={13} /> : <HeartHandshake size={13} />}
          <span>{run.autoHeld ? `Stopped: ${watch.text}` : watch.text}</span>
          {!!watch.at && <time title={`Last looked ${fullTime(watch.at)}`}>{agoShort(watch.at)}</time>}
        </div>
      )}
    </div>
  );
}

// ---- conversation -----------------------------------------------------------

function Transcript({ run, tota, messages, waits, onPage, onParts, onOpen, onPr, onSettings }: { onParts: () => void; onPr: (pr: PrPageOf) => void; onPage: (m: Message) => void; run: Run; tota: Tota; messages: Message[]; /** Threads it still waits for. */ waits: number; onOpen: (id: string) => void; onSettings: () => void }) {
  const end = useRef<HTMLDivElement>(null);
  const stick = useRef(true);

  // Follow new output unless the reader has scrolled up.
  useEffect(() => {
    const box = end.current?.closest('.scroll');
    if (!box) return;
    const onScroll = () => {
      stick.current = box.scrollHeight - box.scrollTop - box.clientHeight < 80;
    };
    box.addEventListener('scroll', onScroll);
    return () => box.removeEventListener('scroll', onScroll);
  }, []);
  useEffect(() => {
    const box = end.current?.closest('.scroll');
    if (stick.current && box) box.scrollTop = box.scrollHeight;
  }, [messages, run.gates.length]);

  const parts = run.parts?.length ? partsIn(messages) : undefined;
  const planned = planIn(messages, tota.desk?.plan, run.id);
  // Fold runs of tool calls together so the conversation stays readable.
  const blocks = useMemo(() => {
    const out: (Message | Message[])[] = [];
    for (const m of messages) {
      if (m.role === 'tool' && (m.tool === 'submit_plan' || m.tool === 'ask_user')) continue;
      if (m.role === 'assistant' && !m.text.trim()) continue;
      const last = out[out.length - 1];
      if (threadOf(m) || isPage(m) || m === planned || m === parts) out.push(m);
      else if (m.role === 'tool' && Array.isArray(last)) last.push(m);
      else out.push(m.role === 'tool' ? [m] : m);
    }
    return out;
  }, [messages, planned, parts]);

  // Counted from your last message or decision, not from any earlier turn.
  const since = [...messages].reverse().find((m) => m.role === 'user' || (m.role === 'info' && DECISION.test(m.text)))?.at ?? run.createdAt;
  // The time in the queue is not work.
  const from = Math.max(since, run.lineAt ?? 0);

  return (
    <div className="transcript">
      {blocks.map((b, i) =>
        Array.isArray(b) ? (
          <Tools key={b[0].id} run={run.id} tools={b} live={i === blocks.length - 1 && run.status === 'running'} />
        ) : threadOf(b) ? (
          <ThreadCard key={b.id} m={b} thread={tota.runs.find((r) => r.id === threadOf(b))} onOpen={onOpen} />
        ) : isPage(b) ? (
          <PageCard key={b.id} m={b} onOpen={() => onPage(b)} />
        ) : b === parts ? (
          <PartsCard key={b.id} run={run} runs={tota.runs} onOpen={onParts} />
        ) : b === planned ? (
          <DayPlan key={b.id} tota={tota} onOpen={onOpen} onPr={onPr} />
        ) : b.change ? (
          <ChangeCard key={b.id} m={b} run={run.id} tota={tota} />
        ) : (
          <Bubble key={b.id} run={run.id} m={b} onOpen={onOpen} onSettings={onSettings} />
        ),
      )}
      {run.status === 'error' && <TryAgain run={run} tota={tota} />}
      {inLine(run) && <InQueue run={run} tota={tota} />}
      {(run.status === 'running' || run.status === 'queued') && !inLine(run) && (
        <div className="working">
          <span className="pulse" />
          {run.status === 'queued' ? (
            'Waiting for another task to finish'
          ) : (
            <>
              <span className="shimmer">Working</span>
              <span className="elapsed">
                <Elapsed from={from} />
              </span>
            </>
          )}
        </div>
      )}
      {waits > 0 && (
        <div className="working">
          <span className="pulse" />
          Goes on when {plural(waits, 'thread')} {waits === 1 ? 'is' : 'are'} done
        </div>
      )}
      <div ref={end} className="transcript-end" />
    </div>
  );
}

/** A failure is seldom the end: the service may be back, or another model can take over. */
function TryAgain({ run, tota }: { run: Run; tota: Tota }) {
  const [busy, setBusy] = useState(false);
  const go = async (model?: string) => {
    setBusy(true);
    await tota.attempt(() => api.tryAgain(run.id, model));
    setBusy(false);
  };
  const others = modelOptions(tota).filter((o) => o.value !== run.model);
  if (run.outcome === 'discarded') return null;
  return (
    <div className="try-again">
      <button className="btn primary" disabled={busy} onClick={() => void go()}>
        <RefreshCw size={14} />
        Try again
      </button>
      {others.length > 0 && <Picker below label="Try again with another model" value="" empty={{ label: 'Use another model', icon: <Cpu size={14} /> }} options={others} disabled={busy} onChange={(m) => void go(m)} />}
    </div>
  );
}

/** Notes the engine writes when you answer something. */
const DECISION = /^(Approved|Declined)\b|^You (approved|asked for|answered|let|stopped)\b/;

function Note({ text }: { text: string }) {
  const hit = DECISION.exec(text);
  if (!hit) return <div className="info">{text}</div>;
  const no = /Declined|asked for|stopped/.test(hit[0]);
  const [first, ...rest] = text.split('\n');
  return (
    <div className="decided">
      <span className={no ? 'decided-mark no' : 'decided-mark'}>{no ? <X size={11} /> : <Check size={11} />}</span>
      <span className="decided-text" title={first}>{first}</span>
      {rest.length > 0 && <div className="decided-note">{rest.join('\n')}</div>}
    </div>
  );
}

const Bubble = React.memo(function Bubble({ run, m, onOpen, onSettings }: { run: string; m: Message; onOpen: (id: string) => void; onSettings: () => void }) {
  if (m.step) return <FlowMark m={m} />;
  if (m.role === 'user' && m.from) {
    const { id, title, workspace } = m.from;
    return (
      <div className="bubble-thread">
        <button className="from" title="Open that thread" onClick={() => onOpen(id)}>
          <ListTree size={13} />
          <strong>{title}</strong>
          <span className="dim">{baseName(workspace)}</span>
        </button>
        <Md text={m.text} />
      </div>
    );
  }
  if (m.role === 'user') {
    const pictures = m.pictures ?? [];
    return (
      <>
        {pictures.length > 0 && <Sent run={run} names={pictures} />}
        {!(pictures.length && m.text === ONLY_PICTURES) && <div className="bubble-user">{m.text}</div>}
      </>
    );
  }
  if (m.role === 'assistant') return <Md text={m.text} />;
  if (m.role === 'info') return <Note text={m.text} />;
  const setup = /api key|auth|credential|not installed|401|403|model|spending limit/i.test(m.text);
  return (
    <div className="error-box">
      <AlertTriangle size={15} />
      <div>
        <div className="error-text">{m.text}</div>
        {setup && (
          <button className="btn" onClick={onSettings}>
            Open settings
          </button>
        )}
      </div>
    </div>
  );
});

const VERBS: Record<string, string> = {
  read: 'Read', write: 'Wrote', edit: 'Edited', bash: 'Ran', grep: 'Searched', find: 'Looked for', ls: 'Listed',
  git_read: 'Read git', pr_read: 'Read pull request', github: 'GitHub:', setup: 'Set up workspace', submit_evidence: 'Wrote review notes', submit_review: 'Wrote the review', submit_parts: 'Split the work', submit_verdict: 'Handed in the result', show_bug: 'Showed the bug', check: 'Checked the project', propose: 'Prepared', serve: 'Ran the app', look: 'Looked at', show_page: 'Made a page', save_project_notes: 'Saved project notes', threads: 'Used threads', your_day: 'Your day:', tota_settings: 'Tota’s settings', tota_routines: 'Tota’s routines', tota_rules: 'Tota’s rules', tota_projects: 'Tota’s projects', tota_tasks: 'Tota’s tasks', tota_connections: 'Tota’s connections', open_pull_request: 'Opened pull request',
};

const DOING: Record<string, string> = {
  read: 'Reading', write: 'Writing', edit: 'Editing', bash: 'Running', grep: 'Searching', find: 'Looking for', ls: 'Listing',
  git_read: 'Reading git', pr_read: 'Reading pull request', github: 'GitHub:', setup: 'Setting up workspace', submit_evidence: 'Writing review notes', submit_review: 'Writing the review', submit_parts: 'Splitting the work', submit_verdict: 'Handing in the result', show_bug: 'Showing the bug', check: 'Checking the project', propose: 'Preparing', serve: 'Running the app', look: 'Looking at', show_page: 'Making a page', save_project_notes: 'Saving project notes', threads: 'Using threads', your_day: 'Your day:', tota_settings: 'Tota’s settings', tota_routines: 'Tota’s routines', tota_rules: 'Tota’s rules', tota_projects: 'Tota’s projects', tota_tasks: 'Tota’s tasks', tota_connections: 'Tota’s connections', open_pull_request: 'Opening pull request',
};

export function Tools({ tools, live, run }: { tools: Message[]; live: boolean; run: string }) {
  const [open, setOpen] = useState(false);
  const failed = tools.filter((t) => t.ok === false && !saysNo(t)).length;
  const pictures = tools.filter(isPicture);
  const [all, setAll] = useState(false);
  // The newest show how it is now. Many of them would push everything else out of sight.
  const seen = all || open || pictures.length <= ONE_ROW ? pictures : pictures.slice(-ONE_ROW);
  const gallery = pictures.length > 0 && (
    <div className="shots">
      {seen.map((t) => (
        <Shot key={t.id} run={run} m={t} />
      ))}
      {!open && pictures.length > ONE_ROW && (
        <button className="link-btn shots-all" aria-expanded={all} onClick={() => setAll(!all)}>
          <Images size={13} />
          {all ? 'Show fewer' : `Show all ${pictures.length} pictures`}
        </button>
      )}
    </div>
  );
  const kinds = [...tools.reduce((all, t) => all.set(t.tool ?? '', (all.get(t.tool ?? '') ?? 0) + 1), new Map<string, number>())].sort((a, b) => b[1] - a[1]).slice(0, 4);
  const shown = open || tools.length <= 3 ? tools : live ? tools.slice(-2) : [];
  return (
    <div className="tools">
      {tools.length > 3 && (
        <button className="tools-more" aria-expanded={open} onClick={() => setOpen(!open)}>
          <ChevronRight size={13} className={`chev ${open ? 'open' : ''}`} />
          {plural(tools.length, 'step')}
          <Bits>
            {kinds.map(([tool, n]) => <Bit key={tool} icon={TOOL_ICONS[tool] ?? Plug} name={`${VERBS[tool] ?? tool} ${n} times`}>{n}</Bit>)}
            {failed > 0 && <Bit icon={CircleX} tone="coral" name={`${failed} failed`}>{failed}</Bit>}
          </Bits>
        </button>
      )}
      {/* What it does right now stays at the end, where you look. */}
      {live && gallery}
      {shown.map((t) => (
        <Tool key={t.id} t={t} />
      ))}
      {!live && gallery}
    </div>
  );
}

/** Pictures shown before the rest is folded away. */
const ONE_ROW = 3;
const isPicture = (m: Message) => m.tool === 'look' && m.ok === true;

const Tool = React.memo(function Tool({ t }: { t: Message }) {
  const [open, setOpen] = useState(false);
  const long = t.text.includes('\n') || t.text.length > 90;
  const canOpen = !!t.output || long;
  const verb = (t.ok === undefined ? DOING : VERBS)[t.tool ?? ''] ?? t.tool;
  const says = t.text.split('\n')[0];
  const Icon = TOOL_ICONS[t.tool ?? ''] ?? Plug;
  const no = saysNo(t);
  const failed = t.ok === false && !no;
  const how = failed ? ', failed' : no ? ', answered no' : '';
  return (
    <div className="tool">
      <button className="tool-line" disabled={!canOpen} aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className={`tool-dot ${t.ok === undefined ? 'live' : failed ? 'bad' : no ? 'ok' : 'ok did-' + t.tool}`} title={`${verb}${how}`}>
          {t.ok === undefined ? <span className="pulse" /> : failed ? <X size={12} aria-hidden /> : <Icon size={12} aria-hidden />}
        </span>
        {/* The icon and what it was done to say it all. The word is for a screen reader. */}
        <span className={t.ok === undefined ? 'shimmer' : says ? 'sr' : undefined}>{verb}{says && how}</span>
        <span className="tool-arg">{says}</span>
      </button>
      <Reveal open={open}>
        <pre className="tool-out">
          {long && <Code text={t.text} language={t.tool === 'bash' || t.tool === 'setup' ? 'bash' : undefined} />}
          {long && t.output && '\n\n'}
          {t.output && <Code text={t.output} language={t.tool === 'read' ? languageOf(t.text) : undefined} />}
        </pre>
      </Reveal>
    </div>
  );
});

// ---- changes ------------------------------------------------------------------

function ChangesTab({ run, tota, messages, form, setForm }: { run: Run; tota: Tota; messages: Message[]; form: boolean; setForm: (on: boolean) => void }) {
  const [changes, setChanges] = useState<Changes | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [target, setTarget] = useState<PrTarget | null | undefined>();
  const [file, setFile] = useState<OpenFile | null>(null);
  const [focus, setFocus] = useState<Focus | null>(null);
  const [outgoing, setOutgoing] = useState<Changes | null>(null);
  // The task began from the user's uncommitted edits, which a pull request would include.
  const mixed = !!run.headSha && run.headSha !== run.baseSha;
  const active = isActive(run.status);

  const load = useCallback(async () => {
    try {
      setChanges(await api.changes(run.id));
      setError(null);
    } catch (e) {
      setError(errorText(e));
    }
  }, [run.id]);
  useEffect(() => {
    void load();
  }, [load, run.updatedAt]);

  const act = async (name: string, fn: () => Promise<unknown>, done?: string) => {
    setBusy(name);
    const ok = await tota.attempt(fn, done);
    setBusy(null);
    // The likeliest refusal is "changed since you looked", so look again.
    if (!ok) await load();
    return ok;
  };

  // Where it goes and what else it brings along is known before anything can be sent.
  const prepare = useCallback(async (again = false) => {
    if (!again) setTarget(undefined);
    const ok = await tota.attempt(async () => {
      const [to, all] = await Promise.all([api.prTarget(run.id), mixed ? api.changes(run.id, true) : null]);
      setOutgoing(all);
      setTarget(to);
    });
    // After a failed try the form stays, with what was typed.
    if (!ok && !again) setForm(false);
  }, [run.id, mixed]);
  useEffect(() => {
    if (form) void prepare();
  }, [form, prepare]);
  const none = !!changes && changes.files.length === 0;
  // Your own earlier commits can go out without anything new on top.
  const nothing = none && !!target && target.commits.length === 0 && !outgoing?.files.length;
  const ready = form && target !== undefined && !!changes && !nothing;
  useEffect(() => {
    if (!form || !nothing) return;
    setForm(false);
    tota.say('There is nothing to open a pull request with');
  }, [form, nothing]);

  if (error) return <Empty title="Could not read the changes">{error}</Empty>;
  if (!changes) return null;
  if (none && !ready) {
    return (
      <Empty title={run.outcome === 'discarded' ? 'These changes were discarded' : active ? 'No changes yet' : 'This task changed no files'}>
        {!active && run.worktree && !run.pr && (
          <>
            <p>Commits you made before it can still go out from here.</p>
            <button className="btn" disabled={form} onClick={() => setForm(true)}>
              <GitPullRequest size={14} className="ink-sage" />
              {form ? 'Checking…' : 'Open pull request'}
            </button>
          </>
        )}
      </Empty>
    );
  }

  const checks = checksIn(messages);
  const taken = messages.filter(isPicture);
  const pictures = taken.slice(-4);
  const ev = run.evidence;
  const applied = run.appliedTree === changes.tree;
  const published = run.outcome === 'pr' && run.settledTree === changes.tree;
  const settled = applied || published;
  const shown = form && outgoing ? outgoing : changes;
  const read = (path: string) => api.runFile(run.id, shown.tree, path);

  return (
    <div className="changes">
      {form && outgoing && (
        <div className="warn">
          <AlertTriangle size={14} />
          This pull request also includes the uncommitted edits you started from. The full change is shown below.
        </div>
      )}
      <FileList files={shown.files} onGo={(path) => setFocus((f) => ({ path, n: (f?.n ?? 0) + 1 }))} />
      {shown.warnings.map((w) => (
        <div key={w} className="warn">
          <AlertTriangle size={14} />
          {w}
        </div>
      ))}

      {(ev || checks.length > 0 || pictures.length > 0) && !active && (
        <div className="evidence">
          {ev?.summary && (
            <div>
              <Point icon={Sparkles} tone="blue">What changed</Point>
              <Md text={ev.summary} />
            </div>
          )}
          {ev?.verification && (
            <div>
              <Point icon={ClipboardCheck} tone="violet">Checked, says the agent</Point>
              <Md text={ev.verification} />
            </div>
          )}
          <div>
            <Point icon={ShieldCheck} tone="sage">Checks Tota saw run</Point>
            {checks.length === 0 ? (
              <p>None. No test, lint or build command ran.</p>
            ) : (
              <ul className="checks">
                {checks.slice(-6).map((c) => (
                  <li key={c.id} className={c.ok ? 'ok' : 'bad'}>
                    {c.ok ? <Check size={13} /> : <X size={13} />}
                    <code>{c.command}</code>
                    {c.note && <span className="dim">{c.note}</span>}
                  </li>
                ))}
              </ul>
            )}
          </div>
          {pictures.length > 0 && (
            <div className="wide">
              <Point icon={Image} tone="blue">What it looks like</Point>
              <div className="shots">
                {pictures.map((m) => (
                  <Shot key={m.id} run={run.id} m={m} />
                ))}
              </div>
            </div>
          )}
          {run.flow?.goals.some((g) => g.met) && (
            <div className="wide">
              <Point icon={SearchCheck} tone="sage">Checked by a second agent</Point>
              <Goals goals={run.flow.goals} />
            </div>
          )}
          {!!ev?.assumptions?.length && <List icon={Lightbulb} title="Assumptions" items={ev.assumptions} />}
          {!!ev?.untested?.length && <List icon={FlaskConicalOff} tone="amber" title="Not tested" items={ev.untested} />}
        </div>
      )}

      <Diff diff={shown.diff} files={shown.files} focus={focus} read={read} onOpen={(path) => setFile({ path })} />
      {file && (
        <CodeFile
          file={file}
          read={read}
          onEditor={run.worktree ? (path, line) => void tota.attempt(() => api.open(run.id, 'editor', path, line)) : undefined}
          onClose={() => setFile(null)}
        />
      )}

      {!active && (
        <div className="decide">
          {ready ? (
            <PrForm
              target={target}
              run={run}
              pictures={taken.slice(-8)}
              tota={tota}
              busy={busy === 'pr'}
              onCancel={() => setForm(false)}
              onSubmit={async (f) => {
                const ok = await act('pr', async () => {
                  const { warning } = await api.publish({ ...f, runId: run.id, tree: shown.tree, commits: target?.commits.length ?? 0, base: target?.base ?? '' });
                  tota.say(warning ?? (run.pr ? 'Pull request updated' : 'Pull request opened'), !!warning);
                });
                if (ok) setForm(false);
                // Keep what was typed, but show what would be sent now.
                else await prepare(true);
              }}
            />
          ) : (
            <>
              {settled ? <Bit icon={CircleCheck} tone="sage" name="Nothing new since your last decision">Up to date</Bit> : <Bit icon={GitBranch} name="Based on">{run.baseBranch || 'your last commit'}</Bit>}
              <span className="btns">
                <button
                  className="btn"
                  disabled={!!busy || applied}
                  title="Copy these changes into your working tree, uncommitted"
                  onClick={() => void act('apply', () => api.apply(run.id, changes.tree), 'Applied to your working tree')}
                >
                  <FileDown size={14} className="ink-sage" />
                  {busy === 'apply' ? 'Applying…' : 'Apply to my files'}
                </button>
                <button className="btn primary" disabled={!!busy || published || form} onClick={() => setForm(true)}>
                  <GitPullRequest size={14} />
                  {form ? 'Checking…' : run.pr?.state === 'OPEN' ? 'Update pull request' : 'Open pull request'}
                </button>
              </span>
            </>
          )}
        </div>
      )}
    </div>
  );
}

const MANY = 12;

/** Every changed file, first thing. A click goes to its changes. */
function FileList({ files, onGo }: { files: FileChange[]; onGo: (path: string) => void }) {
  const [all, setAll] = useState(false);
  const shown = all || files.length <= MANY + 1 ? files : files.slice(0, MANY);
  const names = shortNames(files.map((f) => f.path));
  return (
    <nav className="changed-files" aria-label="Changed files">
      {shown.map((f) => (
        <button key={f.path} title={`${f.path}${f.status === 'A' ? ', new' : f.status === 'D' ? ', deleted' : ''}`} onClick={() => onGo(f.path)}>
          <FileDiff size={13} className={f.status === 'A' ? 'ink-sage' : f.status === 'D' ? 'ink-coral' : 'ink-blue'} aria-hidden />
          <span>{names.get(f.path)}</span>
          <Lines add={f.additions} del={f.deletions} />
        </button>
      ))}
      {shown.length < files.length && <button onClick={() => setAll(true)}>{files.length - shown.length} more</button>}
    </nav>
  );
}

const Point = ({ icon: Icon, tone = '', children }: { icon: LucideIcon; tone?: Tone; children: React.ReactNode }) => (
  <h3 className="point">
    <Icon size={14} className={`ink-${tone || 'plain'}`} aria-hidden />
    {children}
  </h3>
);

function List({ icon, tone, title, items }: { icon: LucideIcon; tone?: Tone; title: string; items: string[] }) {
  return (
    <div>
      <Point icon={icon} tone={tone}>{title}</Point>
      <ul>
        {items.map((i) => (
          <li key={i}>{i}</li>
        ))}
      </ul>
    </div>
  );
}

export function PrForm({
  target,
  run,
  pictures,
  tota,
  busy,
  onCancel,
  onSubmit,
}: {
  target: PrTarget | null | undefined;
  run: Run;
  /** What the agent saw. The user chooses which of them others get to see. */
  pictures: Message[];
  tota: Tota;
  busy: boolean;
  onCancel: () => void;
  onSubmit: (f: { title: string; body: string; draft: boolean; reportBack: boolean; pictures: string[] }) => void;
}) {
  const ev = run.evidence;
  const src = run.source && !isPull(run.source.kind) ? run.source : null;
  const [title, setTitle] = useState(ev?.prTitle || run.title);
  const [body, setBody] = useState(() =>
    [
      ev?.summary,
      ev?.verification && `**Verification**\n${ev.verification}`,
      proofOf(run.flow),
      ev?.untested?.length && `**Not tested**\n${ev.untested.map((u) => `- ${u}`).join('\n')}`,
      (src?.kind === 'linear' || src?.kind === 'jira' || src?.kind === 'sentry') && `${{ linear: 'Linear', jira: 'Jira', sentry: 'Sentry' }[src.kind]}: ${src.url || src.label}`,
      // Sentry looks for this, and marks the error resolved once it is merged.
      src?.kind === 'sentry' && [src.label, ...(ev?.alsoFixes ?? [])].map((l) => `Fixes ${l}`).join('\n\n'),
    ]
      .filter(Boolean)
      .join('\n\n'),
  );
  const [draft, setDraft] = useState(tota.config?.githubDraftDefault ?? true);
  const [reportBack, setReportBack] = useState(false);
  const [picked, setPicked] = useState<string[]>([]);
  const update = run.pr?.state === 'OPEN';
  return (
    <form
      className="pr-form"
      onSubmit={(e) => {
        e.preventDefault();
        onSubmit({ title, body, draft, reportBack: reportBack && !update, pictures: update ? [] : pictures.filter((m) => picked.includes(m.id)).map((m) => m.id) });
      }}
    >
      <input
        className="field"
        aria-label={update ? 'Commit message' : 'Pull request title'}
        value={title}
        onChange={(e) => setTitle(e.target.value)}
        required
        autoFocus
      />
      {!update && (
        <textarea className="field" aria-label="Description" rows={6} value={body} onChange={(e) => setBody(e.target.value)} />
      )}
      {!update && pictures.length > 0 && (
        <fieldset className="picks">
          <legend>
            <Image size={14} className="ink-blue" aria-hidden />
            Pictures to show in it
            <span className="dim">{picked.length ? `${picked.length} chosen. Everyone who can see the pull request sees them.` : 'None chosen'}</span>
          </legend>
          <div className="shots">
            {pictures.map((m) => (
              <PickShot key={m.id} run={run.id} m={m} on={picked.includes(m.id)} onChange={(on) => setPicked((p) => (on ? [...p, m.id] : p.filter((x) => x !== m.id)))} />
            ))}
          </div>
        </fieldset>
      )}
      {target && <Going to={target} from={run.baseBranch} />}
      <div className="pr-form-foot">
        {!update && (
          <label className="check">
            <input type="checkbox" checked={draft} onChange={(e) => setDraft(e.target.checked)} />
            Draft
          </label>
        )}
        {!update && src && (
          <label className="check">
            <input type="checkbox" checked={reportBack} onChange={(e) => setReportBack(e.target.checked)} />
            Post the link to {src.label}
          </label>
        )}
        <span className="btns">
          <button type="button" className="btn" disabled={busy} onClick={onCancel}>
            Cancel
          </button>
          <button className="btn primary" disabled={busy || !title.trim()}>
            {busy ? 'Pushing…' : update ? 'Push update' : `Push and open${draft ? ' draft' : ''}`}
          </button>
        </span>
      </div>
    </form>
  );
}

// ---- reviews --------------------------------------------------------------------

function ReviewActions({
  run,
  review,
  tota,
  onStarted,
}: {
  run: Run;
  review: string;
  tota: Tota;
  onStarted: (id: string) => void;
}) {
  const [editing, setEditing] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const pr = isPull(run.source?.kind) ? run.source! : null;
  if (editing !== null) {
    return (
      <div className="gate">
        <div className="gate-head">
          <div className="gate-title">Post to {pr!.label} as a comment review</div>
        </div>
        <div className="gate-body">
        <textarea className="field" rows={12} value={editing} onChange={(e) => setEditing(e.target.value)} />
        <div className="gate-actions">
          <button className="btn" onClick={() => setEditing(null)}>
            Cancel
          </button>
          <button
            className="btn primary"
            disabled={busy || !editing.trim()}
            onClick={async () => {
              setBusy(true);
              if (await tota.attempt(() => api.postReview(run.id, editing), 'Review posted')) setEditing(null);
              setBusy(false);
            }}
          >
            Post review
          </button>
        </div>
        </div>
      </div>
    );
  }
  return (
    <div className="line boxed">
      <span className="dim">{pr ? 'Nothing is posted until you choose to.' : 'Turn these findings into a task.'}</span>
      <span className="btns">
        {pr ? (
          <button className="btn primary" onClick={() => setEditing(review)}>
            Post to {pr.label}…
          </button>
        ) : (
          <button
            className="btn primary"
            onClick={() =>
              void tota.attempt(async () => {
                const next = await api.start({
                  mode: 'code',
                  workspace: run.workspace,
                  title: `Fix: ${run.title}`,
                  includeUncommitted: true,
                  flow: 'usual',
                  prompt: `Fix the real problems found in this review. Check each against the code first and skip any that are wrong, saying why.\n\n${review}`,
                });
                onStarted(next.id);
              })
            }
          >
            Fix these
          </button>
        )}
      </span>
    </div>
  );
}
