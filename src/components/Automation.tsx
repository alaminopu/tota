import React, { useEffect, useState } from 'react';
import { AtSign, Bug, CalendarCheck, CircleDot, FilePen, Folder, FolderCog, GitBranch, GitPullRequest, NotebookPen, NotebookText, Power, PowerOff, SearchCheck, Sparkles, Workflow, Zap, type LucideIcon } from 'lucide-react';
import type { DeskConfig, Level, WorkLevels } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { LEVEL_NOTES, LEVELS } from '../lib/desk';
import { baseName } from '../lib/format';
import { homeName, homeOf, projectFor } from '../lib/projects';
import { USUAL } from '../lib/flow';
import { FlowPicker } from './Composer';
import Logo from './Logo';
import { Head, type Tone } from './marks';
import Picker from './Picker';
import { Reveal, SavedInput, Setting, Toggle, useMarker, radio, radioKeys } from './ui';

type Kind = keyof WorkLevels;
export const ROWS: { kind: Kind; title: string; short: string; icon: LucideIcon; tone: Tone }[] = [
  { kind: 'reviews', title: 'Pull requests waiting for your review', short: 'Reviews', icon: SearchCheck, tone: 'sage' },
  { kind: 'mentions', title: 'Slack messages that mention you', short: 'Mentions', icon: AtSign, tone: 'violet' },
  { kind: 'errors', title: 'Errors in Sentry', short: 'Errors', icon: Bug, tone: 'coral' },
  { kind: 'ownPrs', title: 'Your own pull requests', short: 'Your pull requests', icon: GitPullRequest, tone: 'blue' },
  { kind: 'issues', title: 'Issues assigned to you', short: 'Issues', icon: CircleDot, tone: 'amber' },
];

type Notes = Partial<Record<Kind, string>>;
const EXAMPLES: Record<Kind, string> = {
  reviews: 'Check that new endpoints have tests. Be brief about style.',
  mentions: 'Answer in the language of the message. Never promise a date.',
  errors: 'Look for similar errors and fix them together. Don’t open a second pull request for the same cause.',
  ownPrs: 'Keep commits small. Don’t change the public API to please a check.',
  issues: 'Start with a failing test. Leave database changes to me.',
};

/** Settings for work Tota begins by itself. `set` keeps the changes; nothing here starts anything. */
export function Levels({ desk, set, notes, onNotes, about }: { desk: WorkLevels; set: (change: Partial<WorkLevels>) => void; notes?: Notes; /** Without it, instructions can't be given here. */ onNotes?: (change: Notes) => void; /** What the instructions are for, if not for everywhere. */ about?: string }) {
  const [open, setOpen] = useState<Kind | null>(null);
  return (
    <>
      {ROWS.map((r) => {
        const has = !!notes?.[r.kind]?.trim();
        return (
          <React.Fragment key={r.kind}>
            <Setting icon={r.icon} tone={r.tone} title={r.title} help={<span key={desk[r.kind]} className="level-note">{LEVEL_NOTES[r.kind][desk[r.kind]]}</span>}>
              {onNotes && (
                <button
                  className={`note-btn ${has ? 'on' : ''}`}
                  aria-expanded={open === r.kind}
                  aria-label={`Instructions for ${r.title}`}
                  title={has ? `Your instructions: ${notes![r.kind]}` : 'Add your instructions'}
                  onClick={() => setOpen(open === r.kind ? null : r.kind)}
                >
                  {has ? <NotebookText size={15} /> : <NotebookPen size={15} />}
                </button>
              )}
              <LevelPicker label={r.title} value={desk[r.kind]} onChange={(v) => set({ [r.kind]: v })} />
            </Setting>
            {onNotes && (
              <Reveal open={open === r.kind}>
                <div className="level-notes">
                  <SavedInput long aria-label={`Your instructions for ${r.title}`} placeholder={`For example: ${EXAMPLES[r.kind]}`} value={notes?.[r.kind] ?? ''} onSave={(v) => onNotes({ [r.kind]: v.trim() })} />
                  <p>{about ?? 'Every task of this kind gets these. A project with its own choices can add to them.'}</p>
                </div>
              </Reveal>
            )}
          </React.Fragment>
        );
      })}
    </>
  );
}

export const LEVEL_MARKS: Record<Level, { icon: LucideIcon; tone: Tone }> = { off: { icon: PowerOff, tone: '' }, prepare: { icon: FilePen, tone: 'blue' }, do: { icon: Zap, tone: 'violet' } };

function LevelPicker({ label, value, onChange }: { label: string; value: DeskConfig['reviews']; onChange: (v: DeskConfig['reviews']) => void }) {
  const ref = useMarker<HTMLDivElement>();
  return (
    <div className="segmented levels" role="radiogroup" aria-label={label} ref={ref} onKeyDown={radioKeys}>
      {LEVELS.map((l) => (
        <button key={l.value} {...radio(value === l.value)} onClick={() => onChange(l.value)}>
          {React.createElement(LEVEL_MARKS[l.value].icon, { size: 13, className: `ink-${LEVEL_MARKS[l.value].tone || 'plain'}` })}
          {l.label}
        </button>
      ))}
    </div>
  );
}

/** Asked once, on Today. Nothing starts by itself before this. */
export function AutomationCard({ tota, onLater }: { tota: Tota; onLater: () => void }) {
  const [desk, setDesk] = useState(tota.config!.desk);
  const [busy, setBusy] = useState(false);
  return (
    <div className="gate setup-card">
      <div className="gate-head">
        <span className="gate-icon">
          <Sparkles size={15} />
        </span>
        <div className="gate-title">How much should Tota do on its own?</div>
      </div>
      <div className="gate-body">
        <p className="setup-intro">
          Only while this computer is on, and within your daily limits. It never merges unless you turn that on.
        </p>
        <Levels desk={desk} set={(c) => setDesk((d) => ({ ...d, ...c }))} />
        <div className="gate-actions">
          <button className="btn" onClick={onLater}>
            Not now
          </button>
          <button
            className="btn primary"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              if (await tota.updateConfig((c) => ({ desk: { ...c.desk, ...desk, on: true } }))) void api.refreshDesk().catch(() => {});
              setBusy(false);
            }}
          >
            Start working
          </button>
        </div>
      </div>
    </div>
  );
}

export default function AutomationTab({ tota, onProject }: { tota: Tota; onProject: (path: string) => void }) {
  const c = tota.config!;
  const own = c.recentWorkspaces.filter((p) => c.workspaces[p]?.levels);
  const set = async (change: Partial<DeskConfig>) => {
    if (await tota.updateConfig((now) => ({ desk: { ...now.desk, ...change } }))) void api.refreshDesk().catch(() => {});
  };
  return (
    <>
      <div className="panel">
        <Setting icon={Power} tone="sage" title="Start work by itself" more="While this computer is on, Tota checks your tools every few minutes and starts on what is new. Stopping all tasks pauses this too.">
          <Toggle on={c.desk.on} label="Start work by itself" onChange={(on) => void set({ on })} />
        </Setting>
        <Setting icon={CalendarCheck} tone="amber" title="Tasks per day" help={tota.desk ? `${tota.desk.startedToday} started today` : undefined} more="Your spending limit counts too.">
          <SavedInput
            type="number"
            min={0}
            aria-label="Tasks per day"
            value={String(c.desk.perDay)}
            onSave={(v) => (v.trim() && Number(v) >= 0 ? void set({ perDay: Math.round(Number(v)) }) : tota.say('Tasks per day must be 0 or more', true))}
          />
        </Setting>
        {tota.boot?.platform === 'macos' && (
          <Setting icon={FolderCog} tone="blue" title="Set up new projects" help={c.sandbox ? undefined : 'Needs the sandbox, in Limits'} more="When you add a project, a task installs, checks and starts it in a separate copy, and remembers how. It runs the project’s own scripts, inside the sandbox. You can also start it on the project’s page.">
            <Toggle on={c.setUpProjects && c.sandbox} disabled={!c.sandbox} label="Set up new projects" onChange={(setUpProjects) => void tota.updateConfig({ setUpProjects })} />
          </Setting>
        )}
      </div>
      <Head icon={Zap} tone="violet">How far it goes</Head>
      <div className={`panel ${c.desk.on ? '' : 'asleep'}`}>
        <Levels desk={c.desk} set={(change) => void set(change)} notes={c.desk.notes} onNotes={(n) => void tota.updateConfig((now) => ({ desk: { ...now.desk, notes: { ...now.desk.notes, ...n } } }))} />
      </div>
      <Head icon={GitBranch} tone="sage">What its changes go through</Head>
      <div className="panel">
        <Setting icon={CircleDot} tone="amber" title="Workflow for issues" more="A workflow has a change tested and reviewed before you see it. That costs more than one agent alone.">
          <FlowPicker usual tota={tota} label="Workflow for issues" value={c.desk.workflows?.issues || USUAL} onChange={(issues) => void tota.updateConfig((now) => ({ desk: { ...now.desk, workflows: { ...now.desk.workflows, issues } } }))} />
        </Setting>
        <Setting icon={Bug} tone="coral" title="Workflow for errors">
          <FlowPicker usual tota={tota} label="Workflow for errors" value={c.desk.workflows?.errors || 'bug'} onChange={(errors) => void tota.updateConfig((now) => ({ desk: { ...now.desk, workflows: { ...now.desk.workflows, errors } } }))} />
        </Setting>
      </div>
      {own.length > 0 && (
        <p className="foot-note">
          {own.map((p, i) => (
            <React.Fragment key={p}>
              {i > 0 && (i === own.length - 1 ? ' and ' : ', ')}
              <button className="link" onClick={() => onProject(p)}>
                {baseName(p)}
              </button>
            </React.Fragment>
          ))}{' '}
          {own.length === 1 ? 'has its' : 'have their'} own choices.
        </p>
      )}
      <Projects tota={tota} />
      {tota.secrets.slack && (
        <>
          <h2>Slack</h2>
          <div className="panel">
            <SlackIdentity tota={tota} />
          </div>
        </>
      )}
    </>
  );
}

export function ProjectPicker({ tota, home, label }: { tota: Tota; home: string; label: string }) {
  const c = tota.config!;
  const value = c.desk.projects[home] ?? '';
  return (
    <Picker
      below
      label={label}
      value={value}
      empty={{ label: 'Choose a project', icon: <Folder size={14} /> }}
      options={c.recentWorkspaces.map((p) => ({ value: p, label: baseName(p), icon: <Folder size={14} />, note: p }))}
      onChange={(p) =>
        void tota.updateConfig((now) => ({ desk: { ...now.desk, projects: { ...now.desk.projects, [home]: p } } })).then((ok) => void (ok && api.refreshDesk().catch(() => {})))
      }
    />
  );
}

/** `#` starts a Slack channel, and a bare name is a Linear team. The others say what they are. */
const serviceOf = (home: string) => (home === 'slack' || home.startsWith('#') ? 'slack' : /^(jira|sentry):/.exec(home)?.[1] ?? 'linear');

function Projects({ tota }: { tota: Tota }) {
  const c = tota.config!;
  const homes = new Set(Object.keys(c.desk.projects));
  tota.desk?.items.forEach((i) => ['issue', 'error', 'mention'].includes(i.kind) && !projectFor(c.desk.projects, i.source.kind, i.source.label) && homes.add(homeOf(c.desk.projects, i.source.kind, i.source.label)));
  if (c.recentWorkspaces.length < 2 || homes.size === 0) return null;
  return (
    <>
      <Head icon={Workflow} tone="blue">Where the work belongs</Head>
      <div className="panel">
        {[...homes].sort().map((h) => (
          <Setting key={h} icon={<Logo id={serviceOf(h)} name={serviceOf(h)} />} title={h === 'slack' && [...homes].some((x) => x.startsWith('#')) ? 'Other Slack messages' : homeName(h)}>
            <ProjectPicker tota={tota} home={h} label={`Project for ${homeName(h)}`} />
          </Setting>
        ))}
      </div>
    </>
  );
}

/** Which Slack person the user is, so mentions of them can be found. */
export function SlackIdentity({ tota }: { tota: Tota }) {
  const [people, setPeople] = useState<{ id: string; name: string }[] | null>(null);
  const [q, setQ] = useState('');
  const [open, setOpen] = useState(false);
  const [error, setError] = useState(false);
  useEffect(() => {
    let alive = true;
    api.slackPeople().then((p) => alive && setPeople(p)).catch(() => alive && setError(true));
    return () => {
      alive = false;
    };
  }, []);
  const me = tota.config!.desk.slackUser;
  const save = async (slackUser: string) => {
    setOpen(false);
    setQ('');
    if (await tota.updateConfig((c) => ({ desk: { ...c.desk, slackUser } }))) {
      void api.refreshDesk().catch(() => {});
      void tota.refreshInbox().catch(() => {});
    }
  };
  const found = (people ?? []).filter((p) => p.name.toLowerCase().includes(q.trim().toLowerCase())).slice(0, 8);
  return (
    <Setting title="You are" help={error ? 'Slack’s list of people could not be read. Try again later.' : 'So Tota can tell which messages mention you.'}>
      <div className="person">
        <input
          className="field"
          role="combobox"
          aria-label="Your name in Slack"
          aria-expanded={open}
          aria-controls="slack-people"
          placeholder={me ? people?.find((p) => p.id === me)?.name ?? 'Chosen' : people ? 'Find your name' : 'Loading…'}
          disabled={!people}
          value={q}
          onFocus={() => setOpen(true)}
          onBlur={() => setOpen(false)}
          onChange={(e) => {
            setQ(e.target.value);
            setOpen(true);
          }}
          onKeyDown={(e) => {
            if (e.key === 'Escape') setOpen(false);
            if (e.key === 'Enter' && q.trim() && found.length === 1) void save(found[0].id);
          }}
        />
        {open && people && (
          <div className="picker-list below" id="slack-people" role="listbox" onMouseDown={(e) => e.preventDefault()}>
            {found.map((p) => (
              <button key={p.id} role="option" aria-selected={p.id === me} onClick={() => void save(p.id)}>
                <span className="picker-text">{p.name}</span>
              </button>
            ))}
            {found.length === 0 && <p className="schedule-none">No one by that name</p>}
          </div>
        )}
      </div>
    </Setting>
  );
}
