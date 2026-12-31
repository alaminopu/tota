import React, { useEffect, useId, useRef, useState } from 'react';
import { CornerDownLeft, Folder, FolderPlus, Plus, Repeat, Search as Glass, Settings, Sun, type LucideIcon } from 'lucide-react';
import type { Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { usesClaudeCode } from '../lib/agent';
import { sortNeeds } from '../lib/desk';
import { kindOf, baseName, needsYou } from '../lib/format';
import { search, SETTINGS, type Found } from '../lib/search';
import { PLANS } from './AgentTab';
import { ROWS } from './Automation';
import { openItem } from './DeskList';
import Logo from './Logo';
import { hueOf, StatusTag } from './marks';
import type { PrPageOf } from './PullRequest';
import { TABS, type SettingsTab } from './SettingsView';
import { ModeIcon } from './ui';

export interface Goes {
  task: (id: string) => void;
  pr: (pr: PrPageOf) => void;
  project: (path: string) => void;
  settings: (tab: SettingsTab, row?: string) => void;
  today: () => void;
  routines: () => void;
  newTask: () => void;
  openFolder: () => void;
}
type Entry = Found & { icon: React.ReactNode; end?: React.ReactNode; go: () => void };

/** Pull requests are known by their number, wherever it is written. */
export const numberOf = (url: string) => {
  const n = /\/(?:pull|merge_requests|issues)\/(\d+)/.exec(url)?.[1];
  return n ? `${url.includes('/issues/') ? '' : 'pr '}#${n}` : '';
};

const icon = (Icon: LucideIcon, ink: string) => <Icon size={16} className={ink} aria-hidden />;

function entries(tota: Tota, goes: Goes): Entry[] {
  const needs = sortNeeds(tota.runs.filter(needsYou));
  const task = (r: Run, group: Found['group'], first: boolean): Entry => ({
    id: `task:${r.id}`, group, title: r.title, sub: baseName(r.workspace), at: r.updatedAt, first,
    words: `${r.source?.label ?? ''} ${r.pr ? `pr #${r.pr.number}` : ''} ${r.branch ?? ''} ${r.archived ? 'archived' : ''}`,
    icon: <ModeIcon mode={kindOf(r)} bare />, end: <StatusTag run={r} />, go: () => goes.task(r.id),
  });
  const rest = tota.runs.filter((r) => !needs.includes(r)).sort((a, b) => b.updatedAt - a.updatedAt);
  let recent = 0;
  const mac = tota.boot?.platform === 'macos';
  const there = { mac, other: !mac, slack: tota.secrets.slack, key: !!tota.config && !usesClaudeCode(tota.config) && !PLANS.some((p) => p.id === tota.pi?.defaultProvider) };
  const rows: typeof SETTINGS = [
    ...SETTINGS.filter(([, , , only]) => !only || there[only]),
    ...PLANS.map((p): (typeof SETTINGS)[number] => [p.name, 'agent', `subscription plan sign in ${p.help}`]),
    ...ROWS.map((r): (typeof SETTINGS)[number] => [r.title, 'automation', `${r.short} instructions autonomous level`]),
  ];
  const work = tota.desk ? [...tota.desk.items, ...tota.desk.open] : [];
  const seen = new Set<string>();
  return [
    ...needs.map((r) => task(r, 'Waiting for you', true)),
    ...rest.map((r) => task(r, 'Tasks', !r.archived && recent++ < 4)),
    ...(tota.config?.recentWorkspaces ?? []).map((p): Entry => ({ id: `project:${p}`, group: 'Projects', title: baseName(p), sub: p, first: true, icon: icon(Folder, `ink-${hueOf(p)}`), go: () => goes.project(p) })),
    ...work.flatMap((i): Entry[] => {
      const id = i.url || i.key;
      if (i.dismissed || seen.has(id)) return [];
      seen.add(id);
      return [{ id: `work:${i.key}`, group: 'Pull requests and work', title: i.title, sub: [i.source.label, i.workspace && baseName(i.workspace)].filter(Boolean).join(' · '), words: `${i.who} ${i.source.kind} ${i.state} ${numberOf(i.url)}`, at: i.at, icon: <Logo id={i.source.kind} name={i.source.kind} size={18} />, go: () => openItem(i, tota, goes.task, goes.pr) }];
    }),
    { id: 'do:new', group: 'Do', title: 'New task', words: 'start create ask review', first: true, icon: icon(Plus, 'ink-blue'), go: goes.newTask },
    { id: 'do:folder', group: 'Do', title: 'Open a folder', words: 'add project repository', first: true, icon: icon(FolderPlus, 'ink-amber'), go: goes.openFolder },
    { id: 'do:today', group: 'Do', title: 'Today', words: 'home inbox calendar', icon: icon(Sun, 'ink-amber'), go: goes.today },
    { id: 'do:routines', group: 'Do', title: 'Routines', words: 'schedule cron history', icon: icon(Repeat, 'ink-violet'), go: goes.routines },
    ...TABS.map(([tab, name, Icon, tone]): Entry => ({ id: `tab:${tab}`, group: 'Settings', title: name, sub: 'Settings', words: tab === 'integrations' ? 'connect github slack linear jira sentry gitlab calendar mcp' : '', icon: icon(Icon, `ink-${tone}`), go: () => goes.settings(tab) })),
    ...rows.map(([name, tab, words]): Entry => ({ id: `set:${name}`, group: 'Settings', title: name, sub: TABS.find(([t]) => t === tab)![1], words, icon: icon(Settings, 'ink-plain'), go: () => goes.settings(tab, name) })),
  ];
}

/** Finds tasks, projects, pull requests, settings and things to do from one box. */
export default function Search({ tota, goes, onClose }: { tota: Tota; goes: Goes; onClose: () => void }) {
  const [typed, setTyped] = useState('');
  const [at, setAt] = useState(0);
  const box = useRef<HTMLDialogElement>(null);
  const id = useId();
  const groups = search(entries(tota, goes), typed);
  const flat = groups.flatMap((g) => g.items);
  // The list may have become shorter meanwhile.
  const on = Math.min(at, flat.length - 1);
  useEffect(() => box.current?.showModal(), []);
  useEffect(() => box.current?.querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest' }), [on, typed]);
  const pick = (e?: Entry) => {
    if (!e) return;
    onClose();
    e.go();
  };
  return (
    <dialog ref={box} className="search-box" aria-label="Search" onClose={onClose} onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="search-field">
        <Glass size={17} aria-hidden />
        <input
          autoFocus
          role="combobox"
          aria-expanded
          aria-controls={id}
          aria-activedescendant={flat[on] && `${id}-${on}`}
          aria-label="Search"
          placeholder="Find a task, project, pull request or setting"
          spellCheck={false}
          value={typed}
          onChange={(e) => {
            setTyped(e.target.value);
            setAt(0);
          }}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return;
            if (e.key === 'ArrowDown') setAt((on + 1) % Math.max(1, flat.length));
            else if (e.key === 'ArrowUp') setAt((on - 1 + flat.length) % Math.max(1, flat.length));
            else if (e.key === 'Enter') pick(flat[on]);
            else return;
            e.preventDefault();
          }}
        />
        <kbd>esc</kbd>
      </div>
      <div className="search-list" role="listbox" id={id} aria-label="Results">
        {groups.map((g) => (
          <div key={g.group} role="group" aria-label={g.group}>
            <div className="search-group" aria-hidden>{g.group}</div>
            {g.items.map((e) => {
              const n = flat.indexOf(e);
              return (
                <div key={e.id} id={`${id}-${n}`} role="option" aria-selected={n === on} className="search-row" onMouseMove={() => n !== on && setAt(n)} onClick={() => pick(e)}>
                  <span className="search-icon">{e.icon}</span>
                  <span className="search-title">{e.title}</span>
                  {e.sub && <span className="search-sub">{e.sub}</span>}
                  {e.end}
                  <CornerDownLeft size={13} className="search-enter" aria-hidden />
                </div>
              );
            })}
          </div>
        ))}
        {flat.length === 0 && <div className="search-none">Nothing fits “{typed.trim()}”</div>}
      </div>
    </dialog>
  );
}
