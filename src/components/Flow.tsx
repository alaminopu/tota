import React from 'react';
import { Bug, Check, ClipboardList, Code2, FlaskConical, GitPullRequest, SearchCheck, Undo2, Wrench, X, type LucideIcon } from 'lucide-react';
import type { FlowStep, Message } from '../lib/types';

const ICONS: Record<FlowStep['id'], LucideIcon> = { plan: ClipboardList, reproduce: Bug, code: Code2, test: FlaskConical, review: SearchCheck, fix: Wrench, pr: GitPullRequest };

/** The steps of a task's workflow, and where it is. */
export function FlowBar({ steps }: { steps: FlowStep[] }) {
  return (
    <ol className="flow" aria-label="Workflow">
      {steps.map((s) => {
        const Icon = s.state === 'done' ? Check : s.state === 'failed' ? X : ICONS[s.id];
        return (
          <li key={s.id} className={`flow-step ${s.state}`} aria-current={s.state === 'now' ? 'step' : undefined}>
            <span className="flow-dot"><Icon size={13} strokeWidth={2.4} aria-hidden /></span>
            <span className="flow-text">
              <span className="flow-name">{s.name}</span>
              {s.note && <span className="flow-note">{s.note}</span>}
            </span>
          </li>
        );
      })}
    </ol>
  );
}

/** Where a step begins or ends, in the conversation. */
export function FlowMark({ m }: { m: Message }) {
  const { id, name, state } = m.step!;
  const Icon = state === 'failed' ? Undo2 : ICONS[id];
  return (
    <div className={`flow-mark ${state}`}>
      <span className="flow-dot"><Icon size={13} strokeWidth={2.4} aria-hidden /></span>
      <strong>{name}</strong>
      <span className="flow-said">{m.text}</span>
    </div>
  );
}
