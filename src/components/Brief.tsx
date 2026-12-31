import React, { useEffect, useRef, useState } from 'react';
import { CircleX, ClipboardCheck, Clock, Code2, ExternalLink, GitMerge, GitPullRequest, History, ListChecks, ListTodo, MessageCircleQuestion, MessageSquareReply, SearchCheck, User, X } from 'lucide-react';
import type { Note } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { dayName, openOnes } from '../lib/brief';
import { dayKey } from '../lib/desk';
import { plural } from '../lib/format';
import { isPr, pullOf } from '../lib/pr';
import { prPage, SERVICES } from './DeskList';
import Logo from './Logo';
import { Bit, Bits, Head } from './marks';
import type { PrPageOf } from './PullRequest';
import { leave, openLink } from './ui';

const FEW = 5;
const MODES = { code: Code2, review: SearchCheck, ask: MessageCircleQuestion };
type Go = { onOpen: (id: string) => void; onPr: (pr: PrPageOf) => void };

/** The last day you worked, before you plan the new one: what came of it, what was decided and what you still have to get back to. */
export default function Brief({ tota, ...go }: { tota: Tota } & Go) {
  const b = tota.desk?.brief;
  if (!b) return null;
  const { finished, failed, opened, merged, sent } = b.facts;
  const name = b.day ? dayName(b.day, dayKey(Date.now())) : 'Before today';
  const open = openOnes(b);
  return (
    <section className="day-plan brief" aria-label={`${name}, in short`}>
      <div className="day-plan-head">
        <Head icon={History} tone="violet">{name}</Head>
        <Bits>
          {finished > 0 && <Bit icon={ListChecks} tone="blue" name="Finished">{plural(finished, 'task')}</Bit>}
          {failed > 0 && <Bit icon={CircleX} tone="coral" name="Tasks that failed">{failed} failed</Bit>}
          {opened > 0 && <Bit icon={GitPullRequest} tone="sage" name="Pull requests opened">{opened} opened</Bit>}
          {merged > 0 && <Bit icon={GitMerge} tone="violet" name="Pull requests merged">{merged} merged</Bit>}
          {sent > 0 && <Bit icon={MessageSquareReply} tone="violet" name="Replies, comments and reviews">{sent} sent</Bit>}
        </Bits>
      </div>
      {b.recap && <p className="day-plan-intro">{b.recap}</p>}
      <Notes title="Decided" notes={b.decisions} day={b.day} tota={tota} {...go} />
      <Notes title="Follow up" count={open} notes={b.followUps} day={b.day} tota={tota} {...go} />
    </section>
  );
}

function Notes({ title, count, notes, ...rest }: { title: string; count?: number; notes: Note[]; day: string; tota: Tota } & Go) {
  const [all, setAll] = useState(false);
  if (!notes.length) return null;
  const shown = all ? notes : notes.slice(0, FEW);
  const Icon = count === undefined ? ClipboardCheck : ListTodo;
  return (
    <>
      <h3 className="brief-title">
        <Icon size={13} className={count === undefined ? 'ink-sage' : 'ink-amber'} aria-hidden />
        {title}
        {!!count && <span className="count">{count}</span>}
      </h3>
      <ul>
        {shown.map((n) => <Row key={n.id} n={n} {...rest} />)}
      </ul>
      {shown.length < notes.length && <button className="show-more" onClick={() => setAll(true)}>Show {notes.length - shown.length} more</button>}
    </>
  );
}

/** Where a click leads, and how to say so. Nothing when the task was deleted and there is no address. */
export function wayTo({ from }: Note, tota: Tota, { onOpen, onPr }: Go) {
  if (from.kind === 'task' && tota.runs.some((r) => r.id === from.key)) return { name: 'Open the task', go: () => onOpen(from.key) };
  // The task may have been about an issue, so what the pull request is comes from its address. A review the desk no longer has can't be started from there.
  const kind = from.kind === 'review' && !tota.desk?.items.some((i) => i.key === from.key) ? 'pr' : from.kind;
  if (isPr(from.url) && from.workspace) return { name: 'Read the changes', go: () => onPr(prPage({ ...from, kind, source: pullOf(from.url) })) };
  if (/^https?:\/\//.test(from.url)) return { name: `Open in ${SERVICES[from.source?.kind as keyof typeof SERVICES] ?? 'your browser'}`, out: true, go: () => openLink(from.url) };
  const item = tota.desk?.items.find((i) => i.key === from.key);
  // Slack doesn't always give an address. The task about it shows the message.
  return item?.runId && tota.runs.some((r) => r.id === item.runId) ? { name: 'Open the task', go: () => onOpen(item.runId!) } : null;
}

function Row({ n, day, tota, ...go }: { n: Note; day: string; tota: Tota } & Go) {
  const row = useRef<HTMLLIElement>(null);
  // Shown at once, and put right by what comes back.
  const [ticked, setTicked] = useState<boolean | null>(null);
  useEffect(() => setTicked(null), [n.doneAt]);
  const done = ticked ?? !!n.doneAt;
  const way = wayTo(n, tota, go);
  const run = n.from.kind === 'task' ? tota.runs.find((r) => r.id === n.from.key) : undefined;
  const tick = async (on: boolean) => {
    setTicked(on);
    if (!(await tota.attempt(() => api.changeNote(n.id, on ? 'done' : 'open')))) setTicked(null);
  };
  const remove = () => {
    const el = row.current!;
    // By keyboard, the next one is where you go on.
    const next = el.contains(document.activeElement) ? (el.nextElementSibling ?? el.previousElementSibling) : null;
    void leave([el], () => tota.attempt(() => api.changeNote(n.id, 'remove'))).then(() => next?.querySelector<HTMLElement>('.brief-away')?.focus());
  };
  const text = (
    <>
      <span className="brief-text">
        {n.text}
        {way?.out && <ExternalLink size={12} className="desk-out" aria-hidden />}
      </span>
      <Bits className="run-meta">
        {n.who && <Bit icon={User} name="With">{n.who}</Bit>}
        {!n.from.source ? (
          <Bit icon={run && MODES[run.mode]} name={way ? 'From the task' : 'From a task that was deleted'}>{run?.title ?? n.from.title}</Bit>
        ) : (
          <span className="bit" title={run?.title ?? n.from.title}>
            <Logo id={n.from.source.kind} name={n.from.source.kind} size={14} />
            <span>{n.from.source.label}</span>
          </span>
        )}
        {n.day && n.day !== day && <Bit icon={Clock} name="From">{dayName(n.day, dayKey(Date.now()))}</Bit>}
      </Bits>
    </>
  );
  return (
    <li ref={row} className={`brief-row ${done ? 'done' : ''}`}>
      {n.kind === 'follow_up' ? (
        <label className="check" title={done ? 'Not done after all' : 'Tick off'}>
          <input type="checkbox" checked={done} aria-label={`Done: ${n.text}`} onChange={(e) => void tick(e.target.checked)} />
        </label>
      ) : <span className="brief-dot" aria-hidden />}
      {way ? <button className="desk-main" title={way.name} onClick={way.go}>{text}</button> : <div className="desk-main">{text}</div>}
      <button type="button" className="brief-away" aria-label={`Remove ${n.text}`} title="Remove" onClick={remove}>
        <X size={14} aria-hidden />
      </button>
    </li>
  );
}
