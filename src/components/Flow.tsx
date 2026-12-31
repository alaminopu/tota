import React, { useState } from 'react';
import { AlertTriangle, Bug, Check, ChevronDown, CircleDashed, ClipboardList, Code2, FlaskConical, GitPullRequest, Minus, SearchCheck, ShieldCheck, SkipForward, Undo2, Wrench, X, type LucideIcon } from 'lucide-react';
import type { FlowGoal, FlowStep, Message, Run, Workflow } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { isActive } from '../lib/format';
import { canGoOn, canSkip, flowOf, stepsOf } from '../lib/flow';
import { Md, Reveal } from './ui';

const ICONS: Record<string, LucideIcon> = { plan: ClipboardList, reproduce: Bug, code: Code2, test: FlaskConical, review: SearchCheck, fix: Wrench, pr: GitPullRequest };
/** A review can have any name. */
export const stepIcon = (id: string) => ICONS[id] ?? (/secur|safe/i.test(id) ? ShieldCheck : SearchCheck);
export const SAID: Record<FlowStep['state'], string> = { done: 'done', now: 'in progress', todo: 'to do', failed: 'problems found', skipped: 'skipped' };

/** The steps of a workflow, as they show at the top of a task. */
export function StepChips({ w }: { w: Workflow }) {
  return (
    <span className="flow-preview">
      {stepsOf(w).map((s) => {
        const Icon = stepIcon(s.id);
        return (
          <span key={s.id} className="flow-chip">
            <Icon size={12} strokeWidth={2.2} aria-hidden />
            {s.name}
          </span>
        );
      })}
    </span>
  );
}

/** The steps of a task's workflow, where it is, and what has to be true in the end. */
export function FlowBar({ run, tota }: { run: Run; tota: Tota }) {
  const [open, setOpen] = useState(false);
  const flow = flowOf(run);
  if (!flow) return null;
  const { steps, goals, held } = flow;
  const met = goals.filter((g) => g.met === 'yes').length;
  const looked = goals.some((g) => g.met);
  const skip = canSkip(run);
  return (
    <section className="flow" aria-label="Workflow">
      <ol className="flow-steps">
        {steps.map((s) => {
          const Icon = s.state === 'done' ? Check : s.state === 'failed' ? X : s.state === 'skipped' ? Minus : stepIcon(s.id);
          return (
            <li key={s.id} className={`flow-step ${s.state}`} aria-current={s.state === 'now' ? 'step' : undefined} title={s.note ? `${s.name}: ${s.note}` : s.name}>
              <span className={`flow-dot ${s.state === 'now' && isActive(run.status) ? 'live' : ''}`}><Icon size={13} strokeWidth={2.4} aria-label={SAID[s.state]} /></span>
              <span className="flow-text">
                <span className="flow-name">{s.name}</span>
                {s.note && <span className="flow-note">{s.note}</span>}
              </span>
            </li>
          );
        })}
      </ol>
      {held && !isActive(run.status) && (
        <p className="flow-held" role="status">
          <AlertTriangle size={13} aria-hidden />
          <span>{held} Write what to do about it, or open the pull request yourself.</span>
          {canGoOn(run) && (
            <button className="btn small" title="It fails for another reason than this change. The same failure won’t stop it again" onClick={() => void tota.attempt(() => api.skipStep(run.id))}>
              <SkipForward size={13} aria-hidden />
              Go on anyway
            </button>
          )}
        </p>
      )}
      {(goals.length > 0 || skip) && (
        <div className="flow-foot">
          {goals.length > 0 && (
            <button className="flow-more" aria-expanded={open} onClick={() => setOpen(!open)}>
              <ChevronDown size={13} className={open ? 'up' : ''} aria-hidden />
              Done when
              <span className="dim">{looked ? `${met} of ${goals.length} proven` : `${goals.length} to check`}</span>
            </button>
          )}
          {skip && (
            <button className="flow-more" title="Go on without waiting for this step" onClick={() => void tota.attempt(() => api.skipStep(run.id))}>
              <SkipForward size={13} aria-hidden />
              Skip {skip}
            </button>
          )}
        </div>
      )}
      <Reveal open={open}>
        <Goals goals={goals} />
      </Reveal>
    </section>
  );
}

const MET: Record<FlowGoal['met'], [LucideIcon, string, string]> = { yes: [Check, 'ok', 'Proven'], no: [X, 'bad', 'Not met'], unsure: [CircleDashed, 'open', 'Could not be checked'], '': [CircleDashed, 'open', 'Not checked yet'] };

export function Goals({ goals }: { goals: FlowGoal[] }) {
  return (
    <ul className="flow-goals">
      {goals.map((g, i) => {
        const [Icon, tone, said] = MET[g.met] ?? MET[''];
        return (
          <li key={i} className={tone}>
            <Icon size={14} strokeWidth={2.2} aria-label={said} />
            <span>
              {g.text}
              {g.proof && <span className="flow-proof">{g.proof}</span>}
            </span>
          </li>
        );
      })}
    </ul>
  );
}

/** Where a step begins or ends, in the conversation. */
export function FlowMark({ m }: { m: Message }) {
  const { id, name, state } = m.step!;
  const Icon = state === 'failed' ? Undo2 : stepIcon(id);
  return (
    <div className={`flow-mark ${state}`}>
      <div className="flow-line">
        <span className="flow-dot"><Icon size={13} strokeWidth={2.4} aria-hidden /></span>
        <strong>{name}</strong>
        <span className="flow-said"><Md text={m.text} /></span>
      </div>
      {m.output && <div className="flow-detail"><Md text={m.output} /></div>}
    </div>
  );
}
