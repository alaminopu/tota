import React, { useState } from 'react';
import { FileDiff, Folder, FolderX, GitBranch, Inbox, LayoutDashboard, ListChecks, Repeat, SlidersHorizontal, type LucideIcon } from 'lucide-react';
import type { Tota } from '../lib/useTota';
import { brief, glance, todoCount } from '../lib/desk';
import { baseName, plural } from '../lib/format';
import { inboxOf } from '../lib/inbox';
import { useWork } from '../lib/work';
import type { InboxSource } from './IntegrationsView';
import InboxView from './InboxView';
import { Bit, Bits, Glance, hueOf, type Tone } from './marks';
import ProjectSettings from './ProjectSettings';
import type { PrPageOf } from './PullRequest';
import RoutinesView from './RoutinesView';
import TaskList from './TaskList';
import { Board } from './Today';
import { Empty, useMarker } from './ui';

export type ProjectTab = 'overview' | 'inbox' | 'tasks' | 'routines' | 'settings';

/** Everything about one project: its work, its tasks and its own settings. */
export default function ProjectView({
  tota,
  path,
  tab,
  onTab,
  missing,
  onRemove,
  onOpen,
  onPr,
  onSettings,
  onAutomation,
  onConnect,
  onShared,
}: {
  tota: Tota;
  path: string;
  tab: ProjectTab;
  onTab: (t: ProjectTab) => void;
  /** The folder is gone. */
  missing: boolean;
  onRemove: () => void;
  onOpen: (id: string) => void;
  onPr: (pr: PrPageOf) => void;
  onSettings: () => void;
  onAutomation: () => void;
  onConnect: (source: InboxSource) => void;
  onShared: (path: string) => void;
}) {
  const work = useWork(tota, path);
  const tabs = useMarker<HTMLDivElement>();
  // The one open before is still loaded for a moment.
  const ws = tota.workspace?.path === path ? tota.workspace : null;
  const inbox = ws && tota.inbox ? inboxOf(tota.inbox, tota.config!.desk.projects, path, work.runs, tota.config!.inboxDismissed).todo.length : 0;
  const routines = tota.routines.filter((r) => r.workspace === path).length;
  const TABS: [ProjectTab, string, number, LucideIcon, Tone][] = [
    ['overview', 'Overview', work.needs.length, LayoutDashboard, 'amber'],
    ['inbox', 'Inbox', inbox, Inbox, 'blue'],
    ['tasks', 'Tasks', work.runs.filter((r) => !r.archived).length, ListChecks, 'sage'],
    ['routines', 'Routines', routines, Repeat, 'violet'],
    ['settings', 'Settings', 0, SlidersHorizontal, ''],
  ];
  return (
    <section>
      <header className="page-head project-head">
        <span className={`tile project-tile tone-${hueOf(path)}`}>
          <Folder size={18} />
        </span>
        <div>
          <h1>{baseName(path)}</h1>
          <div className="page-sub">
            <Glance parts={glance(work.needs, work.working.length, todoCount(work.desk))} text={brief(work.needs, work.working.length, todoCount(work.desk), 0)} />
            {ws?.isGit && (
              <Bits>
                <Bit icon={GitBranch} name={path}>{ws.branch}</Bit>
                {ws.changedFiles > 0 && <Bit icon={FileDiff} tone="amber" name={plural(ws.changedFiles, 'uncommitted file')}>{ws.changedFiles}</Bit>}
              </Bits>
            )}
          </div>
        </div>
      </header>
      {missing ? (
        <Empty icon={<FolderX size={20} />} title="This folder was not found">
          <p>
            <span className="mono">{path}</span> was moved or deleted. Open it again from its new place, or remove it here.
          </p>
          <button className="btn" onClick={onRemove}>
            Remove from Tota
          </button>
        </Empty>
      ) : (
        <>
          <div className="tabs" role="tablist" ref={tabs}>
            {TABS.map(([id, name, n, Icon, tone]) => (
              <button key={id} role="tab" aria-selected={tab === id} onClick={() => onTab(id)}>
                <Icon size={14} className={`ink-${tone || 'plain'}`} />
                {name}
                {n > 0 && <span className="count">{n}</span>}
              </button>
            ))}
          </div>
          {tab === 'overview' && <Board tota={tota} work={work} project={path} onOpen={onOpen} onSettings={onSettings} onPr={onPr} onAll={() => onTab('tasks')} onShared={onShared} />}
          {tab === 'inbox' && (ws ? <InboxView tota={tota} onPr={onPr} onStarted={onOpen} onSettings={onConnect} /> : <div className="line dim">Loading…</div>)}
          {tab === 'tasks' && <Tasks tota={tota} runs={work.runs} onOpen={onOpen} />}
          {tab === 'routines' && <RoutinesView tota={tota} project={path} onOpen={onOpen} onConnect={onConnect} />}
          {tab === 'settings' && (ws ? <ProjectSettings tota={tota} ws={ws} onOpen={onOpen} onAutomation={onAutomation} onRemove={onRemove} /> : <div className="line dim">Loading…</div>)}
        </>
      )}
    </section>
  );
}

function Tasks({ tota, runs, onOpen }: { tota: Tota; runs: Tota['runs']; onOpen: (id: string) => void }) {
  const [q, setQ] = useState('');
  if (runs.length === 0) return <Empty title="No tasks yet">Everything handed to an agent in this project is kept here.</Empty>;
  return (
    <div className="group">
      <input className="field search" type="search" placeholder="Search tasks" aria-label="Search tasks" value={q} onChange={(e) => setQ(e.target.value)} />
      <TaskList tota={tota} runs={runs} query={q} onOpen={onOpen} />
    </div>
  );
}
