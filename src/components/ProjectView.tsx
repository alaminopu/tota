import React, { useState } from 'react';
import { Folder, FolderX, GitBranch } from 'lucide-react';
import type { Tota } from '../lib/useTota';
import { brief, todoCount } from '../lib/desk';
import { baseName, plural } from '../lib/format';
import { inboxOf } from '../lib/inbox';
import { useWork } from '../lib/work';
import type { InboxSource } from './IntegrationsView';
import InboxView from './InboxView';
import ProjectSettings from './ProjectSettings';
import type { PrPageOf } from './PullRequest';
import RoutinesView from './RoutinesView';
import { Board, RunRow } from './Today';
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
}) {
  const work = useWork(tota, path);
  const tabs = useMarker<HTMLDivElement>();
  // The one open before is still loaded for a moment.
  const ws = tota.workspace?.path === path ? tota.workspace : null;
  const inbox = ws && tota.inbox ? inboxOf(tota.inbox, tota.config!.desk.projects, path, work.runs, tota.config!.inboxDismissed).todo.length : 0;
  const routines = tota.routines.filter((r) => r.workspace === path).length;
  const TABS: [ProjectTab, string, number][] = [
    ['overview', 'Overview', work.needs.length],
    ['inbox', 'Inbox', inbox],
    ['tasks', 'Tasks', work.runs.length],
    ['routines', 'Routines', routines],
    ['settings', 'Settings', 0],
  ];
  return (
    <section>
      <header className="page-head project-head">
        <span className="tile project-tile">
          <Folder size={18} />
        </span>
        <div>
          <h1>{baseName(path)}</h1>
          <p>
            <span>{brief(work.needs, work.working.length, todoCount(work.desk), 0)}</span>
            {ws?.isGit && (
              <span className="project-branch" title={path}>
                <GitBranch size={12} />
                {ws.branch}
                {ws.changedFiles > 0 && `, ${plural(ws.changedFiles, 'uncommitted file')}`}
              </span>
            )}
          </p>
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
            {TABS.map(([id, name, n]) => (
              <button key={id} role="tab" aria-selected={tab === id} onClick={() => onTab(id)}>
                {name}
                {n > 0 && <span className="count">{n}</span>}
              </button>
            ))}
          </div>
          {tab === 'overview' && <Board tota={tota} work={work} project={path} onOpen={onOpen} onSettings={onSettings} onPr={onPr} onAll={() => onTab('tasks')} />}
          {tab === 'inbox' && (ws ? <InboxView tota={tota} onPr={onPr} onStarted={onOpen} onSettings={onConnect} /> : <div className="line dim">Loading…</div>)}
          {tab === 'tasks' && <Tasks runs={work.runs} onOpen={onOpen} />}
          {tab === 'routines' && <RoutinesView tota={tota} project={path} onShowToday={() => onTab('overview')} />}
          {tab === 'settings' && (ws ? <ProjectSettings tota={tota} ws={ws} onOpen={onOpen} onAutomation={onAutomation} onRemove={onRemove} /> : <div className="line dim">Loading…</div>)}
        </>
      )}
    </section>
  );
}

function Tasks({ runs, onOpen }: { runs: Tota['runs']; onOpen: (id: string) => void }) {
  const [q, setQ] = useState('');
  const found = runs.filter((r) => r.title.toLowerCase().includes(q.trim().toLowerCase()));
  if (runs.length === 0) return <Empty title="No tasks yet">Everything handed to an agent in this project is kept here.</Empty>;
  return (
    <div className="group">
      <input className="field search" type="search" placeholder="Search tasks" aria-label="Search tasks" value={q} onChange={(e) => setQ(e.target.value)} />
      {found.length === 0 && <Empty title="No tasks match" />}
      {found.slice(0, 200).map((r) => (
        <RunRow key={r.id} run={r} onOpen={onOpen} />
      ))}
    </div>
  );
}
