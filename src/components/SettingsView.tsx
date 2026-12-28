import React, { useEffect, useState } from 'react';
import { Activity, Bell, BellRing, Bot, Box, Coins, FileWarning, Footprints, Layers, Monitor, Moon, Palette, Plug, Repeat, ScrollText, ShieldCheck, Sun, Zap, type LucideIcon } from 'lucide-react';
import type { Tota } from '../lib/useTota';
import { money } from '../lib/format';
import { setTheme, theme, type Theme } from '../lib/theme';
import ActivityView from './ActivityView';
import AgentTab from './AgentTab';
import AutomationTab from './Automation';
import IntegrationsView, { type InboxSource } from './IntegrationsView';
import { Head, type Tone } from './marks';
import { Rules } from './ProjectSettings';
import { radio, radioKeys, SavedInput, Setting, Toggle, useMarker } from './ui';

export type SettingsTab = 'agent' | 'automation' | 'integrations' | 'rules' | 'limits' | 'appearance' | 'activity';
const TABS: [SettingsTab, string, LucideIcon, Tone][] = [
  ['agent', 'Agent', Bot, 'blue'],
  ['automation', 'Automation', Zap, 'violet'],
  ['integrations', 'Integrations', Plug, 'sage'],
  ['rules', 'Rules', ScrollText, 'blue'],
  ['limits', 'Limits', ShieldCheck, 'coral'],
  ['appearance', 'Appearance', Palette, 'amber'],
  ['activity', 'Activity', Activity, 'violet'],
];

/** Services that can't be used until the user signs in again. */
export const signIns = (tota: Tota) => tota.integrations.filter((s) => s.enabled && s.status === 'signin').length;

export default function SettingsView({
  tota,
  tab,
  onTab,
  source,
  onSource,
  onOpen,
  onProject,
}: {
  tota: Tota;
  tab: SettingsTab;
  onTab: (t: SettingsTab) => void;
  /** What to show first under Integrations. */
  source: InboxSource | null;
  onSource: (s: InboxSource | null) => void;
  onOpen: (run: string) => void;
  onProject: (path: string) => void;
}) {
  const tabs = useMarker<HTMLDivElement>();
  return (
    <section className="settings">
      <header className="page-head">
        <h1>Settings</h1>
      </header>
      <div className="tabs" role="tablist" ref={tabs}>
        {TABS.map(([id, name, Icon, tone]) => (
          <button key={id} role="tab" aria-selected={tab === id} onClick={() => onTab(id)}>
            <Icon size={14} className={`ink-${tone || 'plain'}`} />
            {name}
            {id === 'integrations' && signIns(tota) > 0 && <span className="nav-count">{signIns(tota)}</span>}
          </button>
        ))}
      </div>
      {tab === 'agent' && <AgentTab tota={tota} />}
      {tab === 'automation' && <AutomationTab tota={tota} onProject={onProject} />}
      {tab === 'integrations' && <IntegrationsView tota={tota} source={source} onSource={onSource} />}
      {tab === 'rules' && <RulesTab tota={tota} />}
      {tab === 'limits' && <LimitsTab tota={tota} />}
      {tab === 'appearance' && <AppearanceTab tota={tota} />}
      {tab === 'activity' && <ActivityView tota={tota} onOpen={onOpen} />}
    </section>
  );
}

const THEMES: { id: Theme; name: string; icon: React.ReactNode }[] = [
  { id: 'system', name: 'System', icon: <Monitor size={14} /> },
  { id: 'light', name: 'Light', icon: <Sun size={14} /> },
  { id: 'dark', name: 'Dark', icon: <Moon size={14} /> },
];

function AppearanceTab({ tota }: { tota: Tota }) {
  const picked = tota.config!.theme || theme();
  const marker = useMarker<HTMLDivElement>();
  return (
    <div className="panel">
      <Setting icon={Palette} tone="amber" title="Theme">
        <div className="segmented themes" role="radiogroup" aria-label="Theme" ref={marker} onKeyDown={radioKeys}>
          {THEMES.map((t) => (
            <button
              key={t.id}
              {...radio(picked === t.id)}
              onClick={() => {
                setTheme(t.id);
                void tota.updateConfig({ theme: t.id });
              }}
            >
              {t.icon}
              {t.name}
            </button>
          ))}
        </div>
      </Setting>
    </div>
  );
}

function RulesTab({ tota }: { tota: Tota }) {
  return (
    <>
      <p className="tab-note">Every task in every project follows these.</p>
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
        <Setting icon={Coins} tone="amber" title="Dollars per day" help={`${money(tota.spentToday)} spent today`} more="Based on pi’s cost estimates. 0 means no limit.">
          {number('dailyCapUsd', 'Daily limit', 0)}
        </Setting>
        <Setting icon={Footprints} tone="blue" title="Steps before asking you">
          {number('maxStepsPerRun', 'Steps', 1)}
        </Setting>
        <Setting icon={Layers} tone="violet" title="Tasks at the same time" help="Others wait their turn">
          {number('maxConcurrent', 'Tasks at the same time', 1)}
        </Setting>
        <Setting icon={Repeat} tone="sage" title="Routine tasks per day">{number('maxRoutineRunsPerDay', 'Routine tasks per day', 0)}</Setting>
      </div>
      <Head icon={ShieldCheck} tone="coral">Safety</Head>
      <div className="panel">
        <Setting icon={FileWarning} tone="coral" title="Ask before editing sensitive files" help="One pattern per line" more="Tasks ask before changing a file that matches one of these. Matches are also flagged in review.">
          <Toggle on={c.planGateSensitive} label="Ask before editing sensitive files" onChange={(v) => void tota.updateConfig({ planGateSensitive: v })} />
        </Setting>
        <Patterns value={c.sensitivePaths} onSave={(sensitivePaths) => void tota.updateConfig({ sensitivePaths })} />
        {tota.boot?.platform === 'macos' ? (
          <Setting
            icon={Box}
            tone="sage"
            title="Sandbox"
            help="Commands write only to the task’s copy"
            more="Commands can write only to the task’s copy of the project, temp folders and package caches, and can’t read your keychain, model keys or other stored credentials. They can still use the network. Turn off only if a build tool needs more access."
          >
            <Toggle on={c.sandbox} label="Sandbox" onChange={(v) => void tota.updateConfig({ sandbox: v })} />
          </Setting>
        ) : (
          <Setting icon={Box} tone="coral" title="Sandbox" help="Only available on macOS. Here, a task’s commands run with your own permissions and can read your credentials.">
            <span className="tag">Not available</span>
          </Setting>
        )}
      </div>
      <Head icon={Bell} tone="amber">Notifications</Head>
      <div className="panel">
        <Setting icon={BellRing} tone="amber" title="When a task finishes or needs me">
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
