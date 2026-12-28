import React, { useState } from 'react';
import { ArrowRight, Folder, Repeat, ScrollText, Settings, Undo2 } from 'lucide-react';
import type { Change, Message } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { Bit, type Tone } from './marks';
import { Md } from './ui';

export const AREAS = {
  settings: { icon: Settings, tone: 'blue' as Tone, name: 'Settings' },
  routine: { icon: Repeat, tone: 'sage' as Tone, name: 'Routine' },
  rule: { icon: ScrollText, tone: 'violet' as Tone, name: 'Rule' },
};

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
      {c.area === 'routine' && c.text && (
        <div className="gate-doc">
          <Md text={c.text} />
        </div>
      )}
    </>
  );
}

const DONE = { settings: { '': 'Settings changed' }, routine: { add: 'New routine', edit: 'Routine changed', remove: 'Routine removed' }, rule: { add: 'New rule', edit: 'Rule changed', remove: 'Rule removed' } } as Record<string, Record<string, string>>;

/** Something the agent changed about Tota, in the conversation where you asked for it. */
export default function ChangeCard({ m, run, tota }: { m: Message; run: string; tota: Tota }) {
  const [busy, setBusy] = useState(false);
  const c = m.change;
  if (!c) return null;
  const { icon: Icon, tone } = AREAS[c.area] ?? AREAS.settings;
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
          <button className="btn small" disabled={busy} onClick={() => void undo()}>
            <Undo2 size={13} />
            Undo
          </button>
        )}
      </div>
      <ChangeRows c={c} />
    </div>
  );
}
