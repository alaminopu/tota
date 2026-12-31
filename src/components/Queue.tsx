import React, { useState } from 'react';
import { ArrowDown, ArrowUp, ChevronsUp, GripVertical, ListOrdered, Play, Trash2 } from 'lucide-react';
import type { Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { kindOf } from '../lib/format';
import { queueOf, moved } from '../lib/queue';
import { Act, Bit, Bits, Head, ProjectBit } from './marks';
import { Menu, ModeIcon, type MenuItem } from './ui';

/** Only the next one has a reason to wait besides the ones before it, and a part that needs another. */
const why = (r: Run, at: number) => (at <= 0 || r.part?.needs.length ? r.lineWhy : '');

/** Tasks that start one after the other. Each project has its own order, which can be dragged around. */
export default function Queue({ tota, runs, onOpen, showRepo }: { tota: Tota; runs: Run[]; onOpen: (id: string) => void; showRepo?: boolean }) {
  const [held, setHeld] = useState<Run | null>(null);
  const [over, setOver] = useState<string | null>(null);
  const places = [...new Set(runs.map((r) => r.workspace))];
  if (!places.length) return null;
  const put = (r: Run, to: number) => {
    const ids = queueOf(tota.runs, r.workspace).map((x) => x.id);
    if (ids[to] !== r.id) void tota.attempt(() => api.changeQueue('order', moved(ids, r.id, to)));
  };
  return (
    <div className="group queue">
      <Head icon={ListOrdered} tone="violet" count={runs.length}>Up next</Head>
      {places.map((place) => {
        const all = queueOf(runs, place);
        return (
          <ol key={place}>
            {all.map((r, i) => {
              const items: MenuItem[] = [
                ...(i > 1 ? [{ label: 'Move to the top', icon: <ChevronsUp size={14} />, run: () => put(r, 0) }] : []),
                ...(i > 0 ? [{ label: 'Move up', icon: <ArrowUp size={14} />, run: () => put(r, i - 1) }] : []),
                ...(i < all.length - 1 ? [{ label: 'Move down', icon: <ArrowDown size={14} />, run: () => put(r, i + 1) }] : []),
                { label: 'Remove', icon: <Trash2 size={14} />, danger: true, confirm: 'Remove this task?', run: () => void tota.attempt(() => api.changeQueue('remove', [r.id])) },
              ];
              // The line shows on the side it will land on.
              const side = over === r.id && held && held.id !== r.id && held.workspace === place ? (all.indexOf(all.find((x) => x.id === held.id)!) < i ? 'below' : 'above') : '';
              return (
                <li
                  key={r.id}
                  className={`run-line queued ${held?.id === r.id ? 'held' : ''} ${side}`}
                  draggable={all.length > 1}
                  onDragStart={(e) => {
                    e.dataTransfer.effectAllowed = 'move';
                    e.dataTransfer.setData('text/plain', r.title);
                    setHeld(r);
                  }}
                  onDragEnd={() => {
                    setHeld(null);
                    setOver(null);
                  }}
                  onDragOver={(e) => {
                    if (held?.workspace !== place) return;
                    e.preventDefault();
                    if (over !== r.id) setOver(r.id);
                  }}
                  onDrop={(e) => {
                    if (held?.workspace !== place) return;
                    e.preventDefault();
                    put(held, i);
                  }}
                >
                  {all.length > 1 && <GripVertical size={14} className="grip" aria-hidden />}
                  <button className="run-row" onClick={() => onOpen(r.id)}>
                    <span className="queue-n">{i + 1}</span>
                    <ModeIcon mode={kindOf(r)} />
                    <span className="run-main">
                      <span className="run-title">{r.title}</span>
                      {(showRepo || why(r, i)) && (
                        <Bits className="run-meta">
                          {showRepo && <ProjectBit path={r.workspace} />}
                          {why(r, i) && <Bit icon={ListOrdered} name="Waits">{r.lineWhy}</Bit>}
                        </Bits>
                      )}
                    </span>
                  </button>
                  <Act icon={Play} tone="sage" name={`Start ${r.title} now`} onClick={() => void tota.attempt(() => api.changeQueue('now', [r.id]))} />
                  <Menu label={`More for ${r.title}`} items={items} />
                </li>
              );
            })}
          </ol>
        );
      })}
    </div>
  );
}

/** In the conversation of a task whose turn has not come. */
export function InQueue({ run, tota }: { run: Run; tota: Tota }) {
  const n = queueOf(tota.runs, run.workspace).findIndex((r) => r.id === run.id);
  return (
    <div className="in-queue">
      <ListOrdered size={15} className="ink-violet" aria-hidden />
      <span>{n > 0 ? `Number ${n + 1}` : 'Next'} in the queue{why(run, n) && `. ${run.lineWhy}`}</span>
      <button className="btn small" onClick={() => void tota.attempt(() => api.changeQueue('now', [run.id]))}>
        <Play size={13} className="ink-sage" />
        Start now
      </button>
    </div>
  );
}
