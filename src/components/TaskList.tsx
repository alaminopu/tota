import React, { useEffect, useState } from 'react';
import type { Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { plural } from '../lib/format';
import { nested, settled, shelves, type Shelf } from '../lib/tasks';
import { RunRow } from './Today';
import { Archive, ArchiveRestore, CircleCheck, CircleStop, CircleX, Layers, Rocket, Trash2, type LucideIcon } from 'lucide-react';
import type { Tone } from './marks';
import { Empty, Menu, type MenuItem } from './ui';

const NAMES: [Shelf, string, LucideIcon, Tone][] = [
  ['all', 'All', Layers, ''], ['open', 'Open', Rocket, 'blue'], ['done', 'Done', CircleCheck, 'sage'], ['failed', 'Failed', CircleX, 'coral'], ['stopped', 'Stopped', CircleStop, 'amber'], ['archived', 'Archived', Archive, 'violet'],
];
const PAGE = 100;

/** Every task in a list, by how it ended, with the means to clear it out. */
export default function TaskList({ tota, runs, query, onOpen, showRepo }: { tota: Tota; runs: Run[]; query: string; onOpen: (id: string) => void; showRepo?: boolean }) {
  const [picked, setPicked] = useState<Shelf>('all');
  const [limit, setLimit] = useState(PAGE);
  const q = query.trim().toLowerCase();
  const all = shelves(runs.filter((r) => r.title.toLowerCase().includes(q)));
  // The last one of a kind may just have been put away.
  const shelf = all[picked].length > 0 ? picked : 'all';
  useEffect(() => {
    // Forgotten, so that the list does not jump back once there is one again. A search only hides them.
    if (!q && shelf !== picked) setPicked(shelf);
  }, [q, shelf, picked]);
  const found = all[shelf];
  const ended = shelf === 'archived' ? found : found.filter(settled);
  const count = plural(ended.length, 'task');

  const archive = (on: boolean) => void tota.attempt(() => api.archive(ended.map((r) => r.id), on), `${count} ${on ? 'archived' : 'put back'}`);
  const remove = () =>
    void tota.attempt(async () => {
      for (const r of ended) await api.remove(r.id);
    }, `${count} deleted`);
  const sweep: MenuItem[] = [
    shelf === 'archived'
      ? { label: `Put back ${count}`, icon: <ArchiveRestore size={14} />, run: () => archive(false) }
      : { label: `Archive ${count}`, icon: <Archive size={14} />, run: () => archive(true) },
    { label: `Delete ${count}`, icon: <Trash2 size={14} />, danger: true, confirm: `Delete ${count} for good?`, run: remove },
  ];

  return (
    <>
      <div className="task-bar">
        <div className="chips" role="group" aria-label="Show">
          {NAMES.filter(([id]) => id === 'all' || all[id].length > 0).map(([id, name, Icon, tone]) => (
            <button key={id} aria-pressed={shelf === id} aria-label={`${name}, ${all[id].length}`} title={name} onClick={() => { setPicked(id); setLimit(PAGE); }}>
              <Icon size={14} className={`ink-${tone || 'plain'}`} />
              {shelf === id && name} <span>{all[id].length}</span>
            </button>
          ))}
        </div>
        {ended.length > 1 && <Menu items={sweep} label="Archive or delete these tasks" />}
      </div>
      {found.length === 0 && <Empty title={runs.length === 0 ? 'No tasks yet' : q ? 'No tasks match' : 'Every task is archived'} />}
      {nested(found).slice(0, limit).map(({ run: r, depth }) => (
        <RunRow key={r.id} run={r} depth={depth} tota={tota} onOpen={onOpen} showRepo={showRepo} showCost />
      ))}
      {found.length > limit && (
        <button className="show-more" onClick={() => setLimit(limit + PAGE)}>
          Show {plural(Math.min(PAGE, found.length - limit), 'more task')}
        </button>
      )}
    </>
  );
}
