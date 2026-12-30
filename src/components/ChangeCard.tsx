import React, { useState } from 'react';
import { ArrowRight, Folder, FolderCog, ListOrdered, LogIn, Plug, Repeat, ScrollText, Settings, Undo2 } from 'lucide-react';
import type { Change, Message } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { Bit, type Tone } from './marks';
import { Md } from './ui';

export const AREAS = {
  settings: { icon: Settings, tone: 'blue' as Tone, name: 'Settings' },
  routine: { icon: Repeat, tone: 'sage' as Tone, name: 'Routine' },
  rule: { icon: ScrollText, tone: 'violet' as Tone, name: 'Rule' },
  project: { icon: FolderCog, tone: 'amber' as Tone, name: 'Project' },
  task: { icon: ListOrdered, tone: 'violet' as Tone, name: 'Tasks' },
  connection: { icon: Plug, tone: 'blue' as Tone, name: 'Connection' },
};

/** What the user is asked, and what the button says. */
export function askFor(c: Pick<Change, 'area' | 'op' | 'rows'>): { ask: string; yes: string; danger?: boolean } {
  const n = c.rows.length;
  const these = n === 1 ? 'this task' : `these ${n} tasks`;
  switch (`${c.area} ${c.op}`) {
    case 'routine add': return { ask: 'Add this routine?', yes: 'Add' };
    case 'routine edit': return { ask: 'Change this routine?', yes: 'Change' };
    case 'routine remove': return { ask: 'Remove this routine?', yes: 'Remove' };
    case 'rule add': return { ask: 'Remember this for later tasks?', yes: 'Add' };
    case 'rule edit': return { ask: 'Change this rule?', yes: 'Change' };
    case 'rule remove': return { ask: 'Forget this rule?', yes: 'Remove' };
    case 'project add': return { ask: 'Add this project?', yes: 'Add' };
    case 'project remove': return { ask: 'Take this project off the list?', yes: 'Remove' };
    case 'project set_up': return { ask: 'Set up this project?', yes: 'Set up' };
    case 'task add': return { ask: `Add ${these} to the queue?`, yes: 'Add' };
    case 'task unqueue': return { ask: `Take ${these} out of the queue and delete ${n === 1 ? 'it' : 'them'}?`, yes: 'Delete', danger: true };
    case 'task stop': return { ask: `Stop ${these}?`, yes: 'Stop' };
    case 'task try_again': return { ask: `Try ${these} again?`, yes: 'Try again' };
    case 'task delete': return { ask: `Delete ${these} for good?`, yes: 'Delete', danger: true };
    case 'connection add': return { ask: 'Add this connection?', yes: 'Add' };
    case 'connection edit': return { ask: 'Switch this connection on?', yes: 'Switch on' };
    case 'connection remove': return { ask: 'Remove this connection?', yes: 'Remove' };
    default: return { ask: 'Change this?', yes: 'Change' };
  }
}

/** What was, and what it becomes. The same before you agree and after. */
export function ChangeRows({ c }: { c: Pick<Change, 'area' | 'rows' | 'text' | 'was'> }) {
  return (
    <>
      {c.area === 'rule' && (
        <div className="change-rule">
          {c.was && <del>{c.was}</del>}
          <span>{c.text}</span>
        </div>
      )}
      <dl className="change-rows">
        {c.rows.map((r) => (
          <div key={r.at + r.name}>
            <dt>
              {r.name}
              {r.at && <Bit icon={Folder} name="Project">{r.at}</Bit>}
            </dt>
            <dd>
              {r.from && (
                <>
                  <span className="dim">{r.from}</span>
                  <ArrowRight size={12} aria-label="becomes" />
                </>
              )}
              <strong>{r.to}</strong>
            </dd>
          </div>
        ))}
      </dl>
      {(c.area === 'routine' || c.area === 'task') && c.text && (
        <div className="gate-doc">
          <Md text={c.text} />
        </div>
      )}
    </>
  );
}

const DONE = { settings: { '': 'Settings changed' }, routine: { add: 'New routine', edit: 'Routine changed', remove: 'Routine removed' }, rule: { add: 'New rule', edit: 'Rule changed', remove: 'Rule removed' },
  project: { add: 'New project', remove: 'Project taken off the list', set_up: 'Setting up' },
  task: { add: 'Added to the queue', order: 'Queue in a new order', start_now: 'Starting now', unqueue: 'Taken out of the queue', stop: 'Stopped', try_again: 'Trying again', archive: 'Archived', bring_back: 'Back on the list', delete: 'Deleted' },
  connection: { add: 'New connection', edit: 'Connection changed', remove: 'Connection removed' },
} as Record<string, Record<string, string>>;

/** Something the agent changed about Tota, in the conversation where you asked for it. */
export default function ChangeCard({ m, run, tota }: { m: Message; run: string; tota: Tota }) {
  const [busy, setBusy] = useState(false);
  const c = m.change;
  if (!c) return null;
  const { icon: Icon, tone } = AREAS[c.area] ?? AREAS.settings;
  // A service that was just added often wants to know who you are first.
  const waits = c.area === 'connection' && !c.undone && tota.integrations.find((s) => s.name === c.title && s.enabled && s.status === 'signin');
  const signIn = async (s: { id: string; name: string }) => {
    setBusy(true);
    await tota.attempt(() => api.signInIntegration(s.id), `${s.name} is connected`);
    setBusy(false);
  };
  const undo = async () => {
    setBusy(true);
    await tota.attempt(() => api.undoChange(run, m.id), 'Undone');
    setBusy(false);
  };
  return (
    <div className={`change-card ${c.undone ? 'undone' : ''}`}>
      <div className="change-head">
        <span className={`gate-icon tone-${tone}`}><Icon size={15} /></span>
        <strong>{DONE[c.area]?.[c.op] ?? 'Changed'}</strong>
        {c.title && <span className="change-title">{c.title}</span>}
        {c.undone ? (
          <span className="dim">Undone</span>
        ) : (
          <span className="btns">
            {!c.fixed && (
              <button className="btn small" disabled={busy && !waits} onClick={() => void undo()}>
                <Undo2 size={13} />
                Undo
              </button>
            )}
            {waits && (
              <button className="btn small primary" disabled={busy} onClick={() => void signIn(waits)}>
                <LogIn size={13} />
                Sign in
              </button>
            )}
          </span>
        )}
      </div>
      <ChangeRows c={c} />
    </div>
  );
}
