import React from 'react';
import { ChevronRight, Plus, Split } from 'lucide-react';
import type { Message, Run } from '../lib/types';
import { baseName, isActive } from '../lib/format';
import { family } from '../lib/tasks';
import { StatusTag } from './marks';

/** The task at the top and every thread below it, with the open one marked. Always beside the conversation. */
export function FamilyTree({ run, runs, onOpen, onSub }: { run: Run; runs: Run[]; onOpen: (id: string) => void; onSub: () => void }) {
  const all = family(runs, run.id);
  if (all.length < 2) return null;
  const busy = all.filter((n) => isActive(n.run.status)).length;
  return (
    <aside className="family" aria-label="Threads of this task">
      <div className="family-head">
        <Split size={14} className="ink-violet" />
        Threads
        <span className="count">{all.length - 1}</span>
        {busy > 0 && <span className="dim">{busy} active</span>}
      </div>
      <ul>
        {all.map(({ run: r, depth }) => (
          <li key={r.id} className={`depth-${Math.min(depth, 3)}`}>
            <button className="family-node" aria-current={r.id === run.id ? 'page' : undefined} title={r.title} onClick={() => onOpen(r.id)}>
              <span className="family-text">
                <span className="family-title">{r.title}</span>
                <span className="dim">{baseName(r.workspace)}</span>
              </span>
              <StatusTag run={r} />
            </button>
          </li>
        ))}
      </ul>
      <button className="btn small" title="Work on the side, below this task" onClick={onSub}>
        <Plus size={13} />
        New sub-thread
      </button>
    </aside>
  );
}

/** The thread a tool call started or wrote to. */
export const threadOf = (m: Message) => (m.tool === 'threads' && m.ok ? /^(?:Started|Sent to) (run-[\w-]+),/.exec(m.output ?? '')?.[1] : undefined);

/** That thread, in the conversation where it was started, with how it is doing now. */
export function ThreadCard({ m, thread, onOpen }: { m: Message; thread?: Run; onOpen: (id: string) => void }) {
  const sent = m.output?.startsWith('Sent');
  if (!thread) return <div className="info">{sent ? 'Sent to' : 'Started'} a thread that was deleted since.</div>;
  return (
    <button className="thread-card" onClick={() => onOpen(thread.id)}>
      <span className="thread-mark"><Split size={14} aria-hidden /></span>
      <span className="family-text">
        <span className="family-title">{thread.title}</span>
        <span className="dim">{sent ? 'Message sent' : 'Started'} in {baseName(thread.workspace)}</span>
      </span>
      <StatusTag run={thread} />
      <ChevronRight size={15} className="run-chev" />
    </button>
  );
}
