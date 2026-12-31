import React, { useState } from 'react';
import { Check, ChevronRight, ListOrdered, RefreshCw, Rocket, X } from 'lucide-react';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { planFor, planning, stepsOf, type Step } from '../lib/plan';
import { clock } from '../lib/desk';
import { kindOf, needsYou } from '../lib/format';
import { DeskRow } from './DeskList';
import NeedBody, { hasMore } from './NeedBody';
import { Act, Bits, Head, ProjectBit } from './marks';
import Picker from './Picker';
import type { PrPageOf } from './PullRequest';
import { usePicked } from './Review';
import { ModeIcon, Reveal, StatusTag } from './ui';

/** Asks for a plan. It opens nothing: the plan shows up on Today by itself. */
export function usePlanning(tota: Tota) {
  const [starting, setStarting] = useState(false);
  const run = planning(tota.runs);
  const place = tota.workspace?.exists ? tota.workspace.path : tota.config?.recentWorkspaces[0];
  const make = async () => {
    setStarting(true);
    await tota.attempt(() => api.start({ ...planFor(!!tota.config?.planStarts), workspace: place! }));
    setStarting(false);
  };
  return { run, busy: starting || !!run, can: !!place, make };
}

export function PlanButton({ tota, onOpen }: { tota: Tota; onOpen: (id: string) => void }) {
  const { run, busy, can, make } = usePlanning(tota);
  if (!can) return null;
  return (
    <span className="plan-button">
      <button className="btn small" title={run ? 'See how it goes' : 'Puts everything that waits for you in the best order'} disabled={busy && !run} onClick={() => (run ? onOpen(run.id) : void make())}>
        {busy ? <span className="spinner" /> : <ListOrdered size={13} className="ink-blue" />}
        {busy ? 'Planning your day…' : 'Plan my day'}
      </button>
      {!busy && <PlanChoice tota={tota} />}
    </span>
  );
}

/** What Plan my day does. It is remembered. */
function PlanChoice({ tota }: { tota: Tota }) {
  return (
    <Picker
      label="What it does"
      below
      className="plan-choice"
      value={tota.config?.planStarts ? 'start' : 'plan'}
      options={[
        { value: 'plan', label: 'Plan only', icon: <ListOrdered size={13} />, note: 'You decide what to start' },
        { value: 'start', label: 'Plan and start', icon: <Rocket size={13} />, note: 'Tota also starts up to 5 things it can do' },
      ]}
      onChange={(v) => void tota.updateConfig({ planStarts: v === 'start' })}
    />
  );
}

/** The day in the order an agent put it, ticked off as things get done. */
export default function DayPlan({ tota, onOpen, onPr, onAgain, keys, reviewing }: { tota: Tota; onOpen: (id: string) => void; onPr: (pr: PrPageOf) => void; /** On Today, where it can be made again or taken away. */ onAgain?: boolean; keys?: React.ReactNode; /** While going through what waits, the keys have the place to themselves. */ reviewing?: boolean }) {
  const { run, busy, can, make } = usePlanning(tota);
  const plan = tota.desk?.plan;
  if (!plan) return null;
  const steps = stepsOf(tota.desk!, tota.runs);
  const done = steps.filter((s) => s.done).length;
  const next = steps.find((s) => !s.done);
  return (
    <section className="day-plan" aria-label="Your plan for today">
      <div className="day-plan-head">
        <Head icon={ListOrdered} tone="blue">Your day</Head>
        <span className="day-plan-bar" role="img" aria-label={`${done} of ${steps.length} done`} title={`${done} of ${steps.length} done`}>
          {steps.map((s) => <i key={s.key} className={s.done ? 'done' : ''} />)}
        </span>
        {onAgain && (
          <span className="btns">
            {keys}
            {can && !busy && !reviewing && <PlanChoice tota={tota} />}
            {can && !reviewing && <Act icon={RefreshCw} spin={busy} name={busy ? 'Planning your day…' : `Plan again. This one is from ${clock(plan.at)}`} onClick={() => (run ? onOpen(run.id) : void make())} />}
            {!reviewing && <Act icon={X} name="Take the plan away" onClick={() => void tota.attempt(() => api.clearPlan())} />}
          </span>
        )}
      </div>
      {next ? plan.intro && <p className="day-plan-intro">{plan.intro}</p> : <p className="day-plan-intro">All done. Enjoy the rest of your day.</p>}
      <ol>
        {steps.map((s, i) => (
          <li key={s.key} className={s.done ? 'done' : s === next ? 'next' : ''}>
            <StepRow s={s} n={i + 1} here={onAgain} tota={tota} onOpen={onOpen} onPr={onPr} />
          </li>
        ))}
      </ol>
    </section>
  );
}

function StepRow({ s, n, here, tota, onOpen, onPr }: { s: Step; here?: boolean; n: number; tota: Tota; onOpen: (id: string) => void; onPr: (pr: PrPageOf) => void }) {
  const [chosen, setOpen] = useState(false);
  const picked = usePicked(s.run?.id ?? '');
  const open = chosen || picked;
  const lead = <span className="step-n" aria-hidden>{s.done ? <Check size={12} /> : n}</span>;
  if (s.done)
    return (
      <div className="desk-row">
        {lead}
        <span className="desk-main"><span className="run-title">{s.title}</span></span>
        <span className="sr">Done</span>
      </div>
    );
  if (s.item) return <DeskRow item={s.item} tota={tota} onOpen={onOpen} onPr={onPr} showRepo lead={lead} why={s.why} />;
  const run = s.run!;
  // In the task that made the plan, a click leads there. On Today it can be dealt with right here.
  const folds = here && hasMore(run);
  return (
    <div className={picked ? 'picked' : ''} data-need={here && needsYou(run) ? run.id : undefined} aria-current={picked || undefined}>
      <div className="desk-row">
        {lead}
        <ModeIcon mode={kindOf(run)} />
        <button className="desk-main" title="Open the task" onClick={() => onOpen(run.id)}>
          <span className="run-title">{run.title}</span>
          {s.why && <span className="step-why">{s.why}</span>}
          <Bits className="run-meta"><ProjectBit path={run.workspace} /></Bits>
        </button>
        <StatusTag run={run} />
        {folds ? (
          <button className="step-fold" aria-expanded={open} aria-label={`${open ? 'Hide' : 'Show'} what ${run.title} needs`} title={open ? 'Hide' : 'Show here'} onClick={() => setOpen(!open)}>
            <ChevronRight size={15} className={`run-chev fold ${open ? 'open' : ''}`} />
          </button>
        ) : (
          <ChevronRight size={15} className="run-chev" />
        )}
      </div>
      {folds && (
        <Reveal open={open}>
          <NeedBody run={run} tota={tota} onOpen={onOpen} />
        </Reveal>
      )}
    </div>
  );
}
