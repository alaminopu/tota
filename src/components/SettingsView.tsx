import React, { useEffect, useState } from 'react';
import type { Tota } from '../lib/useTota';
import { money } from '../lib/format';
import AgentTab from './AgentTab';
import AutomationTab from './Automation';
import { Rules } from './ProjectSettings';
import { SavedInput, Setting, Toggle, useMarker } from './ui';

export type SettingsTab = 'agent' | 'automation' | 'rules' | 'limits';
const TABS: [SettingsTab, string][] = [
  ['agent', 'Agent'],
  ['automation', 'Automation'],
  ['rules', 'Rules'],
  ['limits', 'Limits'],
];

export default function SettingsView({ tota, tab, onTab, onProject }: { tota: Tota; tab: SettingsTab; onTab: (t: SettingsTab) => void; onProject: (path: string) => void }) {
  const tabs = useMarker<HTMLDivElement>();
  return (
    <section className="settings">
      <header className="page-head">
        <h1>Settings</h1>
      </header>
      <div className="tabs" role="tablist" ref={tabs}>
        {TABS.map(([id, name]) => (
          <button key={id} role="tab" aria-selected={tab === id} onClick={() => onTab(id)}>
            {name}
          </button>
        ))}
      </div>
      {tab === 'agent' && <AgentTab tota={tota} />}
      {tab === 'automation' && <AutomationTab tota={tota} onProject={onProject} />}
      {tab === 'rules' && <RulesTab tota={tota} />}
      {tab === 'limits' && <LimitsTab tota={tota} />}
    </section>
  );
}

function RulesTab({ tota }: { tota: Tota }) {
  return (
    <>
      <p className="tab-note">Every task in every project follows these. A project can have more of its own, in its settings.</p>
      <Rules tota={tota} />
    </>
  );
}

function LimitsTab({ tota }: { tota: Tota }) {
  const c = tota.config!;
  const number = (key: 'dailyCapUsd' | 'maxStepsPerRun' | 'maxConcurrent' | 'maxRoutineRunsPerDay', label: string, min: number) => (
    <SavedInput
      type="number"
      min={min}
      aria-label={label}
      value={String(c[key])}
      onSave={(v) => {
        const n = Number(v);
        if (v.trim() === '' || !Number.isFinite(n) || n < min) tota.say(`${label} must be at least ${min}`, true);
        else void tota.updateConfig({ [key]: key === 'dailyCapUsd' ? n : Math.round(n) });
      }}
    />
  );
  return (
    <>
      <div className="panel">
        <Setting title="Daily spending limit (USD)" help={`${money(tota.spentToday)} spent today. Based on pi’s cost estimates. 0 means no limit.`}>
          {number('dailyCapUsd', 'Daily limit', 0)}
        </Setting>
        <Setting title="Steps before checking in" help="A task asks you before taking more steps than this.">
          {number('maxStepsPerRun', 'Steps', 1)}
        </Setting>
        <Setting title="Tasks at the same time" help="Others wait in a queue.">
          {number('maxConcurrent', 'Tasks at the same time', 1)}
        </Setting>
        <Setting title="Routine tasks per day">{number('maxRoutineRunsPerDay', 'Routine tasks per day', 0)}</Setting>
      </div>
      <h2>Safety</h2>
      <div className="panel">
        <Setting title="Ask before editing sensitive files" help="Tasks ask before changing a file that matches one of these patterns, one per line. Matches are also flagged in review.">
          <Toggle on={c.planGateSensitive} label="Ask before editing sensitive files" onChange={(v) => void tota.updateConfig({ planGateSensitive: v })} />
        </Setting>
        <Patterns value={c.sensitivePaths} onSave={(sensitivePaths) => void tota.updateConfig({ sensitivePaths })} />
        {tota.boot?.platform === 'macos' ? (
          <Setting
            title="Sandbox"
            help="Commands can write only to the task’s copy of the project, temp folders and package caches, and can’t read your keychain, model keys or other stored credentials. They can still use the network. Turn off only if a build tool needs more access."
          >
            <Toggle on={c.sandbox} label="Sandbox" onChange={(v) => void tota.updateConfig({ sandbox: v })} />
          </Setting>
        ) : (
          <Setting title="Sandbox" help="Only available on macOS. Here, a task’s commands run with your own permissions and can read your credentials.">
            <span className="tag">Not available</span>
          </Setting>
        )}
      </div>
      <h2>Notifications</h2>
      <div className="panel">
        <Setting title="Notify me when a task finishes or needs me">
          <Toggle on={c.notifications} label="Notifications" onChange={(v) => void tota.updateConfig({ notifications: v })} />
        </Setting>
      </div>
    </>
  );
}

function Patterns({ value, onSave }: { value: string[]; onSave: (v: string[]) => void }) {
  const text = value.join('\n');
  const [draft, setDraft] = useState(text);
  useEffect(() => setDraft(text), [text]);
  return (
    <textarea
      className="field mono patterns"
      aria-label="Sensitive file patterns"
      rows={Math.max(3, value.length)}
      value={draft}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => draft !== text && onSave(draft.split('\n').map((l) => l.trim()).filter(Boolean))}
    />
  );
}
