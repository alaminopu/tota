import React, { useState } from 'react';
import { ArrowDown, ArrowUp, ChevronDown, Copy, Cpu, FlaskConical, Folder, NotebookPen, Palette, Plus, Repeat, RotateCcw, SearchCheck, ShieldCheck, Signpost, Trash2, Type, Users, type LucideIcon } from 'lucide-react';
import type { FlowReview, Workflow } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { freeId, MAIN_FILE, MAX_REVIEWS, MAX_ROUNDS, moved, shareTask, TOTAS, withoutWorkflow, withWorkflow, workflowsOf } from '../lib/flow';
import { api } from '../lib/api';
import { baseName, isActive } from '../lib/format';
import { FlowIcon } from './Composer';
import { stepIcon, StepChips } from './Flow';
import { Act } from './marks';
import Picker from './Picker';
import { modelOptions } from './ProjectSettings';
import { Menu, radio, radioKeys, Reveal, SavedInput, Setting, Toggle, useMarker } from './ui';

/** Reviews to begin with. What they say can be changed afterwards. */
const REVIEWS: { value: string; name: string; note: string; icon: LucideIcon; notes: string }[] = [
  { value: 'review', name: 'Review', note: 'Tries it and looks for mistakes', icon: SearchCheck, notes: '' },
  {
    value: 'security',
    name: 'Security',
    note: 'Access, leaks, input and new packages',
    icon: ShieldCheck,
    notes:
      'Look only for security problems that this change brings or leaves open. Who can reach the new code without the right to? Can input from outside end up in a query, a command, a path, a page or a log? Are there secrets in the code, or private data in a response? Is a new package known, needed and pinned? Prove each with a request or a test.',
  },
  {
    value: 'design',
    name: 'Design',
    note: 'How it looks and works for people',
    icon: Palette,
    notes:
      'Start the app and use what changed, with the mouse and with the keyboard only. Take pictures in a wide and a narrow window, and in dark mode if there is one. Look at the empty, loading, long and failing states. Compare it with the pages next to it: spacing, words, colors and controls should be theirs.',
  },
];

/** The user's workflows: what a task goes through before its pull request. */
export default function WorkflowsTab({ tota, onOpen }: { tota: Tota; onOpen: (run: string) => void }) {
  const c = tota.config!;
  const all = workflowsOf(c);
  const [open, setOpen] = useState<string | null>(null);
  const save = (w: Workflow) => tota.updateConfig((now) => ({ workflows: withWorkflow(now, w) }));
  const add = async (from: Workflow, name: string) => {
    const w = { ...from, id: freeId(name, all.map((x) => x.id)), name };
    if (await save(w)) setOpen(w.id);
  };
  return (
    <>
      <p className="tab-intro">What a task goes through before its pull request. A task that is running keeps the steps it started with.</p>
      <div className="flows" data-setting="Workflows">
        {all.map((w) => (
          <Card key={w.id} tota={tota} w={w} open={open === w.id} onOpen={() => setOpen(open === w.id ? null : w.id)} save={(change) => void save({ ...w, ...change })} onCopy={() => void add(w, `${w.name} copy`)} onStarted={onOpen} />
        ))}
      </div>
      <button className="btn" disabled={(c.workflows?.length ?? 0) >= 20} onClick={() => void add(TOTAS[0], 'My workflow')}>
        <Plus size={14} />
        New workflow
      </button>
    </>
  );
}

function Card({ tota, w, open, onOpen, save, onCopy, onStarted }: { tota: Tota; w: Workflow; open: boolean; onOpen: () => void; save: (change: Partial<Workflow>) => void; onCopy: () => void; onStarted: (run: string) => void }) {
  const c = tota.config!;
  const totas = TOTAS.find((t) => t.id === w.id);
  const changed = !!totas && !!c.workflows?.some((x) => x.id === w.id);
  const users = c.recentWorkspaces.filter((p) => c.workspaces[p]?.workflow === w.id);
  const drop = () => void tota.updateConfig((now) => ({ workflows: withoutWorkflow(now, w.id) }));
  const [sharing, setSharing] = useState(false);
  const start = useMarker<HTMLDivElement>();
  const bug = w.start === 'bug';
  const runs = tota.runs.filter((r) => isActive(r.status) && r.flow?.by?.id === w.id).length;
  const about = [changed && 'Changed by you', users.length > 0 && `Used in ${users.map(baseName).join(', ')}`, runs > 0 && `${runs} running`].filter(Boolean).join(' · ');
  const reviews = (next: FlowReview[]) => save({ reviews: next });
  return (
    <section className={`panel flow-card ${open ? 'open' : ''}`} aria-label={w.name}>
      <header className="flow-head">
        <button className="flow-open" aria-expanded={open} onClick={onOpen}>
          <span className="flow-title">
            <FlowIcon w={w} size={16} />
            <strong>{w.name}</strong>
            {about && <span className="dim">{about}</span>}
            <ChevronDown size={14} className={open ? 'up' : ''} aria-hidden />
          </span>
          <StepChips w={w} />
        </button>
        <Menu
          label={`More for ${w.name}`}
          items={[
            { label: 'Copy', icon: <Copy size={14} />, run: onCopy },
            ...((changed || !totas) && c.recentWorkspaces.length ? [{ label: 'Share with the project', icon: <Users size={14} />, run: () => setSharing(true) }] : []),
            ...(changed ? [{ label: 'Back to Tota’s version', icon: <RotateCcw size={14} />, confirm: 'Undo your changes?', run: drop }] : []),
            ...(!totas ? [{ label: 'Delete', icon: <Trash2 size={14} />, danger: true, confirm: users.length ? `${baseName(users[0])} uses it. Delete?` : 'Delete this workflow?', run: drop }] : []),
          ]}
        />
      </header>
      <Reveal open={sharing}>
        <Share tota={tota} w={w} onClose={() => setSharing(false)} onStarted={onStarted} />
      </Reveal>
      <Reveal open={open}>
        <div className="flow-edit">
          {!totas && (
            <Setting icon={Type} tone="blue" title="Name">
              <SavedInput aria-label="Name" maxLength={40} value={w.name} onSave={(name) => name.trim() && save({ name: name.trim() })} />
            </Setting>
          )}
          <Setting icon={Signpost} tone="violet" title="Starts with" help={bug ? 'Tota has to see a test fail before the fix' : 'What has to be true in the end is agreed first'}>
            <div className="segmented" role="radiogroup" aria-label="Starts with" ref={start} onKeyDown={radioKeys}>
              <button {...radio(!bug)} onClick={() => save({ start: 'plan' })}>
                A plan
              </button>
              <button {...radio(bug)} onClick={() => save({ start: 'bug', test: true })}>
                A failing test
              </button>
            </div>
          </Setting>
          <Setting icon={NotebookPen} tone="amber" title="Your instructions" more="For the agent that does the work. They come on top of the rules of the project.">
            <SavedInput long aria-label="Your instructions" placeholder="Update the docs and the changelog too." value={w.notes} onSave={(notes) => save({ notes: notes.trim() })} />
          </Setting>
          <Setting icon={FlaskConical} tone="sage" title="Run and test" help={bug ? 'Always on: Tota has to see that the bug is gone' : 'The project’s check. Set it in the project’s settings'}>
            <Toggle on={w.test} disabled={bug} label="Run and test" onChange={(test) => save({ test })} />
          </Setting>
          {w.reviews.map((r, i) => (
            <ReviewStep key={r.id} tota={tota} r={r} last={i === w.reviews.length - 1} first={i === 0} set={(change) => reviews(w.reviews.map((x) => (x.id === r.id ? { ...x, ...change } : x)))} move={(by) => reviews(moved(w.reviews, i, by))} remove={() => reviews(w.reviews.filter((x) => x.id !== r.id))} />
          ))}
          <div className="flow-add">
            {w.reviews.length === 0 && <span className="warn-text">No other agent looks at it.</span>}
            {w.reviews.length < MAX_REVIEWS && (
              <Picker
                below
                label="Add a review"
                value={'' as string}
                empty={{ label: 'Add a review', icon: <Plus size={14} /> }}
                options={REVIEWS.map(({ value, name, note, icon: Icon }) => ({ value, label: name, note, icon: <Icon size={14} /> }))}
                onChange={(kind) => {
                  const { name, notes } = REVIEWS.find((x) => x.value === kind)!;
                  const same = w.reviews.filter((x) => x.name.startsWith(name)).length;
                  const id = kind === 'review' && !w.reviews.some((x) => x.id === 'review') ? 'review' : freeId(kind, w.reviews.map((x) => x.id));
                  reviews([...w.reviews, { id, name: same ? `${name} ${same + 1}` : name, notes, model: '' }]);
                }}
              />
            )}
          </div>
          <Setting icon={Repeat} tone="blue" title="Goes back to fix" help="Then it asks you. Sooner, if the same problem returns">
            <Picker below label="Goes back to fix" value={String(w.rounds)} options={Array.from({ length: MAX_ROUNDS }, (_, i) => ({ value: String(i + 1), label: i ? `Up to ${i + 1} times` : 'Once' }))} onChange={(n) => save({ rounds: Number(n) })} />
          </Setting>
        </div>
      </Reveal>
    </section>
  );
}

/** Starts a task that adds it to a project's file, so that it goes through a pull request like any change. */
export function Share({ tota, w, onClose, onStarted }: { tota: Tota; w: Workflow; onClose: () => void; onStarted: (run: string) => void }) {
  const projects = tota.config!.recentWorkspaces;
  const [path, setPath] = useState(projects.length === 1 ? projects[0] : '');
  const [busy, setBusy] = useState(false);
  const start = async () => {
    setBusy(true);
    await tota.attempt(async () => onStarted((await api.start(shareTask(w, path))).id));
    setBusy(false);
  };
  return (
    <div className="flow-share">
      <Setting icon={Users} tone="blue" title="Share with the project" help={`A task adds it to ${MAIN_FILE}`} more="It goes through a pull request like any change. Once that is merged, everyone who opens the project in Tota is asked whether to use it.">
        <Picker below label="Project" value={path} empty={{ label: 'Choose a project', icon: <Folder size={14} /> }} options={projects.map((p) => ({ value: p, label: baseName(p), icon: <Folder size={14} />, note: p }))} onChange={setPath} />
        <button className="btn" onClick={onClose}>
          Cancel
        </button>
        <button className="btn primary" disabled={!path || busy} onClick={() => void start()}>
          Start the task
        </button>
      </Setting>
    </div>
  );
}

/** One review, by a fresh agent. */
function ReviewStep({ tota, r, first, last, set, move, remove }: { tota: Tota; r: FlowReview; first: boolean; last: boolean; set: (change: Partial<FlowReview>) => void; move: (by: -1 | 1) => void; remove: () => void }) {
  return (
    <div className="flow-review" role="group" aria-label={r.name}>
      <Setting icon={stepIcon(r.id)} tone="sage" title={r.name} help="A fresh agent that has not seen the conversation">
        <span className="btns">
          <Act icon={ArrowUp} name={`Move ${r.name} up`} disabled={first} onClick={() => move(-1)} />
          <Act icon={ArrowDown} name={`Move ${r.name} down`} disabled={last} onClick={() => move(1)} />
          <Act icon={Trash2} tone="coral" name={`Remove ${r.name}`} onClick={remove} />
        </span>
      </Setting>
      <div className="flow-review-body">
        <SavedInput aria-label={`Name of ${r.name}`} maxLength={30} value={r.name} onSave={(name) => name.trim() && set({ name: name.trim() })} />
        <Picker
          below
          label={`Model for ${r.name}`}
          value={r.model}
          empty={{ label: r.model, icon: <Cpu size={14} /> }}
          options={[{ value: '', label: 'The task’s model', icon: <Cpu size={14} /> }, ...modelOptions(tota)]}
          onChange={(model) => set({ model })}
        />
        <SavedInput long aria-label={`What ${r.name} looks at`} placeholder="What to look at. Without this, it checks everything." value={r.notes} onSave={(notes) => set({ notes: notes.trim() })} />
      </div>
    </div>
  );
}
