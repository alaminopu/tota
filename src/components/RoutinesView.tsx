import React, { useEffect, useState } from 'react';
import { AlertTriangle, Bell, CalendarCheck, CalendarClock, Clock, Folder, Pause, Pencil, Play, Plus, RefreshCw, Repeat, Trash2 } from 'lucide-react';
import type { Mode, Routine, Trigger } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { needs, type Known, type Service } from '../lib/connect';
import { baseName, modeName, agoShort, fullTime } from '../lib/format';
import { nextRun, onDays, whenNext } from '../lib/history';
import { PLAN_TITLE, planFor } from '../lib/plan';
import { isShared, NONE, TOTAS, USUAL, workflowsOf } from '../lib/flow';
import Logo from './Logo';
import Picker from './Picker';
import RoutineHistory from './RoutineHistory';
import { Act, Bit, Bits, Hint } from './marks';
import { Empty, Menu, ModeIcon, Toggle } from './ui';

export const blank = (workspace: string): Routine => ({
  id: '',
  title: '',
  enabled: true,
  workspace,
  mode: 'ask',
  instruction: '',
  createdAt: 0,
  trigger: { kind: 'schedule', channel: '', keyword: '', label: '', everyMinutes: 0, dailyAt: '09:00', days: [] },
});

const WEEKDAYS = [1, 2, 3, 4, 5];
/** Only such a routine can start other work, so only there it is a question. */
export const plans = (r: Pick<Routine, 'startsWork' | 'title' | 'instruction'>) => !!r.startsWork || r.title === PLAN_TITLE || r.instruction.includes(planFor(false).prompt.split('?')[0]) || /\byour_day\b|\bplan (my|the|your) day\b/i.test(`${r.title} ${r.instruction}`);

export const TEMPLATES: { name: string; title: string; mode: Mode; workflow?: string; instruction: string; trigger: Partial<Trigger> }[] = [
  {
    name: 'Review new pull requests',
    title: 'Review new pull requests',
    mode: 'review',
    trigger: { kind: 'github' },
    instruction: 'Review this pull request for bugs, security problems and missing tests. Use pr_read for its description and diff.',
  },
  {
    name: 'Fix labelled Linear issues',
    title: 'Fix issues labelled auto-fix',
    mode: 'code',
    workflow: USUAL,
    trigger: { kind: 'linear', label: 'auto-fix' },
    instruction: 'Resolve this issue with the smallest clean change, and add a test that fails without it.',
  },
  {
    name: 'Answer Slack mentions',
    title: 'Look into Slack mentions',
    mode: 'ask',
    trigger: { kind: 'slack', messages: 'mentions' },
    instruction: 'Investigate this message against the code and prepare a short reply. Explain the likely cause and suggest next steps.',
  },
  {
    name: 'Morning code check',
    title: 'Morning code check',
    mode: 'ask',
    trigger: { kind: 'schedule', dailyAt: '09:00', days: WEEKDAYS },
    instruction: 'Look at commits from the last day and point out anything risky, unfinished or untested.',
  },
  {
    name: 'Plan my day',
    title: PLAN_TITLE,
    mode: 'ask',
    trigger: { kind: 'schedule', dailyAt: '08:30', days: WEEKDAYS },
    instruction: planFor(false).prompt,
  },
  {
    name: 'Weekly summary',
    title: 'Weekly summary',
    mode: 'ask',
    trigger: { kind: 'schedule', dailyAt: '16:00', days: [5] },
    instruction: 'Sum up what changed in this project in the last seven days, for someone who was away: what was finished, what is still open, and what needs attention.',
  },
];

/** The routine as the template has it, in the project already chosen. */
export const fill = (r: Routine, { name: _, trigger, ...rest }: (typeof TEMPLATES)[number]): Routine => ({ ...blank(r.workspace), ...rest, trigger: { ...blank('').trigger, ...trigger } });

const Templates = ({ onPick }: { onPick: (t: (typeof TEMPLATES)[number]) => void }) =>
  TEMPLATES.map((t) => (
    <button key={t.name} type="button" className="btn" onClick={() => onPick(t)}>
      {t.title === PLAN_TITLE ? <CalendarCheck size={15} className="ink-blue" /> : <Source kind={t.trigger.kind ?? 'schedule'} size={18} />}
      {t.name}
    </button>
  ));

function Source({ kind, size = 30 }: { kind: Trigger['kind']; size?: number }) {
  if (kind !== 'schedule') return <Logo id={kind} name={kind} size={size} />;
  return (
    <span className="tile clock" aria-hidden style={{ width: size, height: size }}>
      <Clock size={size * 0.52} />
    </span>
  );
}

const next = (r: Routine) => {
  const at = nextRun(r);
  return at && whenNext(at);
};

function describe(t: Trigger): string {
  switch (t.kind) {
    case 'slack':
      if (t.messages) return `When ${t.messages === 'mentions' ? 'someone mentions you' : 'you get a direct message'} in Slack${t.keyword ? ` with "${t.keyword}"` : ''}`;
      return `When a message in ${t.channel || '#?'}${t.keyword ? ` contains "${t.keyword}"` : ' arrives'}`;
    case 'linear':
    case 'jira': {
      const name = t.kind === 'jira' ? 'Jira' : 'Linear';
      return t.label ? `When a ${name} issue is labelled ${t.label}` : `When a ${name} issue opens`;
    }
    case 'sentry':
      return 'When a new error shows up in Sentry';
    case 'github':
      return 'When a pull request opens';
    default:
      return t.everyMinutes > 0 ? `${t.days?.length ? `${onDays(t.days)}, every` : 'Every'} ${t.everyMinutes} minutes` : `${onDays(t.days)} at ${t.dailyAt}`;
  }
}

/** What was being written when the user left to connect a service. */
let parked: { project?: string; routine: Routine } | null = null;

/** All routines, or with `project` only that one's. */
export default function RoutinesView({ tota, project, onOpen, onConnect }: { tota: Tota; project?: string; onOpen: (id: string) => void; onConnect: (s: Service) => void }) {
  const [editing, setEditing] = useState<Routine | null>(() => (parked && parked.project === project ? parked.routine : null));
  useEffect(() => {
    if (parked?.project === project) parked = null;
  }, [project]);
  const routines = tota.routines.filter((r) => !project || r.workspace === project);
  const ws = project ?? tota.workspace?.path ?? '';

  const save = async (r: Routine) => {
    if (await tota.attempt(() => api.saveRoutine(r), 'Routine saved')) setEditing(null);
  };

  return (
    <section>
      <header className={project ? 'tab-head' : 'page-head'}>
        {project ? (
          <p>Tasks that start on their own here.</p>
        ) : (
          <div>
            <h1>Routines</h1>
            <p>
              Tasks that start on their own.
              <Hint about="routines">While Tota is open. Results wait for you in Today, and nothing is pushed unless you turn on Autopilot.</Hint>
            </p>
          </div>
        )}
        {!editing && (
          <div className="btns">
            {!project && !tota.paused && routines.some((r) => r.enabled) && (
              <Act icon={Pause} tone="coral" name="Pause all. Also stops running tasks, until you resume" onClick={() => void tota.setPaused(true)} />
            )}
            <button className="btn primary" onClick={() => setEditing(blank(ws))}>
              <Plus size={14} />
              New routine
            </button>
          </div>
        )}
      </header>

      {editing && <Form key={editing.id} initial={editing} known={tota} onConnect={(s, routine) => {
        parked = { project, routine };
        onConnect(s);
      }} projects={project ? [] : tota.config!.recentWorkspaces} onCancel={() => setEditing(null)} onSave={save} />}

      {routines.length === 0 && !editing && (
        <Empty icon={<Repeat size={20} className="nav-routines" />} title="No routines yet">
          <p>Start from one of these, or write your own.</p>
          <div className="btns center">
            <Templates onPick={(t) => setEditing(fill(blank(ws), t))} />
          </div>
        </Empty>
      )}

      {routines
        .filter((r) => r.id !== editing?.id)
        .map((r) => (
          <div className="routine" key={r.id}>
            <Toggle on={r.enabled} label={`Turn ${r.title} ${r.enabled ? 'off' : 'on'}`} onChange={(enabled) => void tota.attempt(() => api.saveRoutine({ ...r, enabled }))} />
            <Source kind={r.trigger.kind} />
            <div className="routine-main">
              <div className="routine-title">{r.title}</div>
              <Bits className="routine-sub">
                <Bit icon={r.trigger.kind === 'schedule' ? Clock : Bell} name="Starts">{describe(r.trigger)}</Bit>
                <span className={`bit mode-${r.mode}`} title={modeName[r.mode]}><ModeIcon mode={r.mode} bare /><span className="sr">{modeName[r.mode]}</span></span>
                {!project && <Bit icon={Folder} name="Project">{baseName(r.workspace)}</Bit>}
                {r.enabled && !tota.paused && (next(r) ? (
                  <Bit icon={CalendarClock} name="Runs next">{next(r)}</Bit>
                ) : (
                  !!r.lastCheckedAt && <Bit icon={RefreshCw} name={`Last looked for something new ${fullTime(r.lastCheckedAt)}`}>{agoShort(r.lastCheckedAt)}</Bit>
                ))}
              </Bits>
              {r.enabled && (needs(r.trigger, tota) ? <Need trigger={r.trigger} known={tota} onConnect={onConnect} /> : r.lastError && <div className="routine-sub minus">{r.lastError}</div>)}
              <RoutineHistory routine={r} tota={tota} onOpen={onOpen} />
            </div>
            <Act
              icon={Play}
              tone="sage"
              name={r.trigger.kind === 'schedule' ? 'Run now' : 'Run now, on the latest match. Without one, a read-only try-out'}
              onClick={() => void tota.attempt(async () => onOpen((await api.runRoutine(r.id)).id))}
            />
            <Menu
              items={[
                { label: 'Edit', icon: <Pencil size={14} />, run: () => setEditing(r) },
                { label: 'Delete', icon: <Trash2 size={14} />, danger: true, confirm: 'Delete routine?', run: () => void tota.attempt(() => api.deleteRoutine(r.id)) },
              ]}
            />
          </div>
        ))}
    </section>
  );
}

function Need({ trigger, known, onConnect }: { trigger: Trigger; known: Known; onConnect: (s: Service) => void }) {
  const need = needs(trigger, known);
  return need && (
    <div className="warn">
      <AlertTriangle size={14} />
      <span>{need.text}</span>
      <button type="button" className="btn" onClick={() => onConnect(need.service)}>
        {need.action}
      </button>
    </div>
  );
}

export function Form({ initial, known, projects, onConnect, onCancel, onSave }: { initial: Routine; known: Known; onConnect: (s: Service, now: Routine) => void; /** To choose from. */ projects: string[]; onCancel: () => void; onSave: (r: Routine) => void }) {
  const [r, setR] = useState(initial);
  const [repeat, setRepeat] = useState(initial.trigger.everyMinutes > 0);
  const t = r.trigger;
  const flows = workflowsOf(known.config, known.shared?.[r.workspace]?.agreed);
  const [channels, setChannels] = useState<string[]>([]);
  const listed = t.kind === 'slack' && !t.messages && known.secrets.slack;
  useEffect(() => {
    if (!listed) return;
    let alive = true;
    // Only suggestions: a name can be typed as well.
    api.slackChannels().then((all) => alive && setChannels(all.map((c) => c.name)), () => {});
    return () => void (alive = false);
  }, [listed]);
  const now = () => ({ ...r, trigger: { ...t, everyMinutes: repeat ? t.everyMinutes || 60 : 0 } });
  const trig = (change: Partial<Trigger>) => setR({ ...r, trigger: { ...t, ...change } });
  return (
    <form
      className="form"
      onSubmit={(e) => {
        e.preventDefault();
        onSave(now());
      }}
    >
      {!initial.id && (
        <div className="form-field">
          Template
          <div className="btns wrap">
            <Templates onPick={(t) => { setR((r) => fill(r, t)); setRepeat(false); }} />
          </div>
        </div>
      )}
      <label>
        Name
        <input className="field" value={r.title} onChange={(e) => setR({ ...r, title: e.target.value })} required autoFocus />
      </label>
      {projects.length > 1 && (
        <div className="form-field">
          Project
          <Picker
            below
            label="Project"
            value={r.workspace}
            empty={{ label: r.workspace ? baseName(r.workspace) : 'Choose a project', icon: <Folder size={14} /> }}
            options={projects.map((p) => ({ value: p, label: baseName(p), note: p, icon: <Folder size={14} /> }))}
            onChange={(workspace) => setR({ ...r, workspace })}
          />
        </div>
      )}
      <div className="form-row">
        <label>
          Starts from
          <select className="field" value={t.kind} onChange={(e) => {
            const kind = e.target.value as Trigger['kind'];
            trig({ kind, messages: kind === 'slack' && !t.channel ? 'mentions' : t.messages });
          }}>
            <option value="schedule">A schedule</option>
            <option value="github">A new pull request</option>
            <option value="linear">A Linear issue</option>
            <option value="jira">A Jira issue</option>
            <option value="sentry">A new Sentry error</option>
            <option value="slack">Slack</option>
          </select>
        </label>
        {t.kind === 'schedule' && (
          <>
            <label>
              Repeats
              <select className="field" value={repeat ? 'every' : 'daily'} onChange={(e) => setRepeat(e.target.value === 'every')}>
                <option value="daily">Daily</option>
                <option value="every">Every few minutes</option>
              </select>
            </label>
            {repeat ? (
              <label>
                Minutes between runs
                <input className="field" type="number" min={5} value={t.everyMinutes || 60} onChange={(e) => trig({ everyMinutes: Number(e.target.value) })} />
              </label>
            ) : (
              <label>
                Time
                <input className="field" type="time" value={t.dailyAt} onChange={(e) => trig({ dailyAt: e.target.value })} required />
              </label>
            )}
          </>
        )}
        {t.kind === 'slack' && (
          <>
            <label>
              Which messages
              <select className="field" value={t.messages || 'channel'} onChange={(e) => trig({ messages: e.target.value === 'channel' ? '' : (e.target.value as 'mentions' | 'direct') })}>
                <option value="mentions">That mention me</option>
                <option value="direct">Direct messages to me</option>
                <option value="channel">In a channel</option>
              </select>
            </label>
            {!t.messages && (
              <label>
                Channel
                <input className="field" placeholder="#engineering" list="slack-channels" value={t.channel} onChange={(e) => trig({ channel: e.target.value })} required />
                <datalist id="slack-channels">{channels.map((c) => <option key={c} value={`#${c}`} />)}</datalist>
              </label>
            )}
            <label>
              Containing (optional)
              <input className="field" placeholder={t.messages ? 'deploy' : 'help wanted'} value={t.keyword} onChange={(e) => trig({ keyword: e.target.value })} />
            </label>
          </>
        )}
        {(t.kind === 'linear' || t.kind === 'jira') && (
          <label>
            With label (optional)
            <input className="field" placeholder="auto-fix" value={t.label} onChange={(e) => trig({ label: e.target.value })} />
          </label>
        )}
        {t.kind === 'schedule' && (
          <div className="form-field">
            Days
            <div className="days" role="group" aria-label="Days">
              {['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'].map((name, i) => {
                const on = !t.days?.length || t.days.includes(i + 1);
                return (
                  <button
                    key={name}
                    type="button"
                    aria-pressed={on}
                    aria-label={name}
                    title={name}
                    onClick={() => {
                      const all = t.days?.length ? t.days : [1, 2, 3, 4, 5, 6, 7];
                      const days = on ? all.filter((d) => d !== i + 1) : [...all, i + 1].sort();
                      // None at all would mean every day, so the last one stays.
                      if (days.length) trig({ days: days.length === 7 ? [] : days });
                    }}
                  >
                    {name[0]}
                  </button>
                );
              })}
            </div>
          </div>
        )}
        <label>
          Task type
          <select className="field" value={r.mode} onChange={(e) => setR({ ...r, mode: e.target.value as Mode, workflow: e.target.value === 'code' ? r.workflow || USUAL : '' })}>
            <option value="ask">Ask (read-only)</option>
            <option value="review">Review (read-only)</option>
            <option value="code">Code</option>
          </select>
        </label>
      </div>
      {t.kind === 'slack' && t.messages === 'mentions' && known.config && (
        <p className="dim form-note">Looks in {known.config.slackChannels?.trim() || 'up to 15 channels you are in'}. You choose them in Integrations, Slack.</p>
      )}
      {t.kind === 'slack' && !t.messages && (
        <label className="check">
          <input type="checkbox" checked={!!t.bots} onChange={(e) => trig({ bots: e.target.checked })} />
          Also messages from apps, such as alerts
        </label>
      )}
      <label>
        Instructions
        <textarea className="field" rows={4} value={r.instruction} onChange={(e) => setR({ ...r, instruction: e.target.value })} required />
      </label>
      {r.mode === 'code' && (
        <label>
          Workflow
          <select className="field" value={!r.workflow || r.workflow === USUAL ? r.workflow || NONE : (flows.find((w) => w.id === r.workflow) ?? TOTAS[0]).id} onChange={(e) => setR({ ...r, workflow: e.target.value === NONE ? '' : e.target.value })}>
            <option value={USUAL}>As the project</option>
            {flows.map((w) => (
              <option key={w.id} value={w.id}>
                {w.name}
                {isShared(w.id) && ' (from the project)'}
              </option>
            ))}
            <option value={NONE}>None</option>
          </select>
        </label>
      )}
      {r.mode === 'code' && (
        <label className="check">
          <input type="checkbox" checked={!!r.autopilot} onChange={(e) => setR({ ...r, autopilot: e.target.checked })} />
          Autopilot: open the pull request and fix failing checks without asking
        </label>
      )}
      {r.mode === 'ask' && t.kind === 'schedule' && plans(r) && (
        <label className="check">
          <input type="checkbox" checked={!!r.startsWork} onChange={(e) => setR({ ...r, startsWork: e.target.checked })} />
          Also start up to 5 things without asking
        </label>
      )}
      <Need trigger={t} known={known} onConnect={(s) => onConnect(s, now())} />
      <div className="form-foot">
        <span className="dim">
          {t.kind !== 'schedule' && r.mode === 'code'
            ? 'Because others can write the message, you approve each command it runs.'
            : `Runs in ${baseName(r.workspace)}`}
        </span>
        <span className="btns">
          <button type="button" className="btn" onClick={onCancel}>
            Cancel
          </button>
          <button className="btn primary">Save</button>
        </span>
      </div>
    </form>
  );
}
