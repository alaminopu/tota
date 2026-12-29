import React, { useState } from 'react';
import { ChevronRight, CircleCheck, CircleStop, CircleX, Hand, LoaderCircle, type LucideIcon } from 'lucide-react';
import type { Routine } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { agoShort, fullTime, plural } from '../lib/format';
import { pastOf, type How, type Past } from '../lib/history';
import { Reveal } from './ui';

const LOOK: Record<How, { icon: LucideIcon; tone: string; name: string }> = {
  ok: { icon: CircleCheck, tone: 'sage', name: 'Worked' },
  needs: { icon: Hand, tone: 'amber', name: 'Needs you' },
  works: { icon: LoaderCircle, tone: 'blue', name: 'Working' },
  failed: { icon: CircleX, tone: 'coral', name: 'Failed' },
  stopped: { icon: CircleStop, tone: 'plain', name: 'Stopped' },
};
const DOTS = 12;
const PAGE = 8;

/** What a routine did: a dot for each of the last times, and the list behind them. */
export default function RoutineHistory({ routine, tota, onOpen }: { routine: Routine; tota: Tota; onOpen: (id: string) => void }) {
  const [open, setOpen] = useState(false);
  const [limit, setLimit] = useState(PAGE);
  const past = pastOf(routine, tota.runs);
  if (past.length === 0) return <div className="routine-none">{routine.enabled ? 'Has not run yet' : 'Never ran'}</div>;
  const last = past[0];
  const Icon = LOOK[last.how].icon;
  const failed = past.filter((p) => p.how === 'failed').length;
  return (
    <div className="routine-past">
      <button className="routine-past-head" aria-expanded={open} onClick={() => setOpen(!open)} title={open ? 'Hide the history' : 'Show the history'}>
        <Icon size={14} className={`ink-${LOOK[last.how].tone} ${last.how === 'works' ? 'spin' : ''}`} />
        <span className="routine-last">{LOOK[last.how].name}</span>
        <time title={fullTime(last.at)}>{agoShort(last.at)}</time>
        <span className="routine-dots" role="img" aria-label={`${plural(past.length, 'run')}, ${failed} failed`}>
          {past.slice(0, DOTS).reverse().map((p) => <i key={p.key} className={p.how} title={`${LOOK[p.how].name}, ${fullTime(p.at)}`} />)}
        </span>
        <ChevronRight size={14} className={`run-chev fold ${open ? 'open' : ''}`} />
      </button>
      <Reveal open={open}>
        <div className="routine-list">
          {past.slice(0, limit).map((p) => <Line key={p.key} p={p} onOpen={onOpen} />)}
          {past.length > limit && (
            <button className="show-more" onClick={() => setLimit(limit + 20)}>
              Show {plural(Math.min(20, past.length - limit), 'more run')}
            </button>
          )}
        </div>
      </Reveal>
    </div>
  );
}

function Line({ p, onOpen }: { p: Past; onOpen: (id: string) => void }) {
  const { icon: Icon, tone, name } = LOOK[p.how];
  const inside = (
    <>
      <Icon size={15} className={`ink-${tone} ${p.how === 'works' ? 'spin' : ''}`} aria-label={name} />
      <span className="routine-line-main">
        <span className="run-title">{p.title}</span>
        <span className={p.how === 'failed' ? 'minus' : 'dim'}>
          {p.text}
          {p.times > 1 && ` (${p.times} times)`}
        </span>
      </span>
      <time className="run-time" title={fullTime(p.at)}>{agoShort(p.at)}</time>
      {p.run ? <ChevronRight size={14} className="run-chev" /> : <span className="run-chev-gap" />}
    </>
  );
  return p.run ? (
    <button className="routine-line" onClick={() => onOpen(p.run!.id)}>{inside}</button>
  ) : (
    <div className="routine-line">{inside}</div>
  );
}
