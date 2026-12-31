import React, { useState } from 'react';
import { ChevronRight, CircleDot, CornerDownRight, Hourglass, ListChecks, Pencil, Play, Trash2, Zap } from 'lucide-react';
import type { Part, Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { workflowsOf } from '../lib/flow';
import { baseName, listed, plural, statusText } from '../lib/format';
import { isStuck, isTicked, stateOf, taskOf, tick, type Ticks } from '../lib/parts';
import { inLine } from '../lib/queue';
import { FlowIcon } from './Composer';
import { Bit, Bits, markOf } from './marks';
import Picker from './Picker';
import { Md, Menu, Reveal } from './ui';

/** The workflows a part can have, as they are called here. */
function flows(tota: Tota) {
  const of = (id: 'feature' | 'bug') => {
    const w = workflowsOf(tota.config).find((x) => x.id === id)!;
    return { value: id as Part['flow'], label: w.name, icon: <FlowIcon w={w} /> };
  };
  return [of('feature'), of('bug'), { value: 'quick' as Part['flow'], label: 'Quick change', icon: <Zap size={14} /> }];
}

/** What a research split the work into: which to start, and then what became of each. */
export default function Parts({ run, tota, ticks, setTicks, onOpen }: { run: Run; tota: Tota; /** Kept while another tab is open. */ ticks: Ticks; setTicks: (t: Ticks) => void; onOpen: (id: string) => void }) {
  const parts = run.parts ?? [];
  const [editing, setEditing] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const left = parts.filter((p) => !taskOf(tota.runs, run.id, p));
  const chosen = left.filter((p) => isTicked(ticks, p));
  // The agent can hand in a new list meanwhile, and then the form is gone with its part.
  const open = left.find((p) => p.id === editing);
  const start = async () => {
    setBusy(true);
    if (await tota.attempt(() => api.startParts(run.id, chosen.map((p) => p.id)))) setTicks({ ...ticks, ...Object.fromEntries(chosen.map((p) => [p.id, false])) });
    setBusy(false);
  };
  return (
    <section className="parts" aria-label="Parts">
      <ol>
        {parts.map((p, i) =>
          p === open ? (
            <li key={p.id} className="part">
              <Edit part={p} before={parts.slice(0, i)} tota={tota} onCancel={() => setEditing(null)} onSave={async (next) => (await tota.attempt(() => api.savePart(run.id, next))) && setEditing(null)} />
            </li>
          ) : (
            <Row
              key={p.id}
              n={i + 1}
              part={p}
              parts={parts}
              tota={tota}
              task={taskOf(tota.runs, run.id, p)}
              ticked={isTicked(ticks, p)}
              busy={busy}
              left={left.length > 0}
              onTick={(on) => setTicks(tick(left, ticks, p.id, on))}
              onEdit={() => setEditing(p.id)}
              onRemove={() => void tota.attempt(() => api.removePart(run.id, p.id))}
              onOpen={onOpen}
            />
          ),
        )}
      </ol>
      {left.length > 0 && (
        <div className="parts-foot">
          <span className="dim">They run one after the other in {baseName(run.workspace)}. A part waits until what it needs is done.</span>
          <button className="btn primary" disabled={busy || !chosen.length || !!open} title={open ? 'Save or cancel your change first' : undefined} onClick={() => void start()}>
            <Play size={13} />
            {busy ? 'Starting…' : chosen.length ? `Start ${plural(chosen.length, 'task')}` : 'Start'}
          </button>
        </div>
      )}
    </section>
  );
}

function Row({ n, part: p, parts, tota, task, ticked, busy, left, onTick, onEdit, onRemove, onOpen }: { n: number; part: Part; parts: Part[]; tota: Tota; task?: Run; ticked: boolean; busy: boolean; /** Some of the list can be ticked. */ left: boolean; onTick: (on: boolean) => void; onEdit: () => void; onRemove: () => void; onOpen: (id: string) => void }) {
  const [open, setOpen] = useState(false);
  const flow = flows(tota).find((f) => f.value === p.flow)!;
  const needs = parts.flatMap((x, i) => (p.needs.includes(x.id) ? [{ n: i + 1, title: x.title }] : []));
  const mark = task && markOf(task);
  return (
    <li className="part">
      <div className="part-line">
        {task ? (
          left && <span className="part-tick" />
        ) : (
          <label className="check part-tick">
            <input type="checkbox" checked={ticked} disabled={busy} aria-label={`Start ${p.title}`} onChange={(e) => onTick(e.target.checked)} />
          </label>
        )}
        <button className="part-main" title={task ? 'Open its task' : undefined} aria-expanded={task ? undefined : open} onClick={() => (task ? onOpen(task.id) : setOpen(!open))}>
          <span className="queue-n">{n}</span>
          <span className="run-main">
            <span className="part-title">{p.title}</span>
            <Bits className="run-meta">
              <span className="bit" title="Workflow">{flow.icon}<span>{flow.label}</span></span>
              {needs.length > 0 && <Bit icon={CornerDownRight} name={`Needs ${listed(needs.map((x) => `“${x.title}”`))}`}>Needs {listed(needs.map((x) => String(x.n)))}</Bit>}
              {!task && p.run && <Bit icon={Trash2} name="Tick it to start it again">Its task was deleted</Bit>}
            </Bits>
            {task && inLine(task) && task.lineWhy && <span className={`part-why ${isStuck(tota.runs, task) ? 'stuck' : ''}`}><Hourglass size={12} aria-hidden />{task.lineWhy}</span>}
          </span>
        </button>
        {task && mark && (
          <span className={`tag mark ${mark.tone}`} title={statusText(task)}>
            {mark.icon ? <mark.icon size={14} aria-hidden /> : <span className="spinner" />}
            <span key={stateOf(task)}>{stateOf(task)}</span>
          </span>
        )}
        <button className="btn icon part-fold" aria-expanded={open} aria-label={`${open ? 'Hide' : 'Show'} the details of ${p.title}`} title={open ? 'Hide the details' : 'Show the details'} onClick={() => setOpen(!open)}>
          <ChevronRight size={15} className={`chev ${open ? 'open' : ''}`} />
        </button>
        {!task && (
          <Menu
            label={`More for ${p.title}`}
            items={[
              { label: 'Edit', icon: <Pencil size={14} />, run: onEdit },
              { label: 'Remove', icon: <Trash2 size={14} />, danger: true, confirm: 'Remove this part?', run: onRemove },
            ]}
          />
        )}
      </div>
      <Reveal open={open}>
        <div className="part-more">
          <Md text={p.text} />
          <h3>Done when</h3>
          <ul className="flow-goals">
            {p.doneWhen.map((d) => <li key={d}><CircleDot size={13} aria-hidden /><span>{d}</span></li>)}
          </ul>
        </div>
      </Reveal>
    </li>
  );
}

function Edit({ part, before, tota, onSave, onCancel }: { part: Part; before: Part[]; tota: Tota; onSave: (p: Part) => Promise<unknown>; onCancel: () => void }) {
  const [p, setP] = useState(part);
  const [points, setPoints] = useState(part.doneWhen.join('\n'));
  const [busy, setBusy] = useState(false);
  const doneWhen = points.split('\n').map((d) => d.trim()).filter(Boolean);
  return (
    <form
      className="part-edit"
      aria-label={`Edit ${part.title}`}
      onSubmit={async (e) => {
        e.preventDefault();
        setBusy(true);
        await onSave({ ...p, doneWhen });
        setBusy(false);
      }}
    >
      <label>Title<input className="field" value={p.title} maxLength={90} autoFocus onChange={(e) => setP({ ...p, title: e.target.value })} /></label>
      <label>What to do<textarea className="field" rows={7} value={p.text} maxLength={8000} onChange={(e) => setP({ ...p, text: e.target.value })} /></label>
      <label>Done when, one on each line<textarea className="field" rows={3} value={points} onChange={(e) => setPoints(e.target.value)} /></label>
      <div className="part-flow">Workflow<Picker below label="Workflow" value={p.flow} options={flows(tota)} onChange={(flow) => setP({ ...p, flow })} /></div>
      {before.length > 0 && (
        <fieldset>
          <legend>Needs</legend>
          {before.map((b, i) => (
            <label key={b.id} className="check">
              <input type="checkbox" checked={p.needs.includes(b.id)} onChange={(e) => setP({ ...p, needs: before.filter((x) => (x.id === b.id ? e.target.checked : p.needs.includes(x.id))).map((x) => x.id) })} />
              <span>{i + 1}. {b.title}</span>
            </label>
          ))}
        </fieldset>
      )}
      <div className="gate-actions">
        <button type="button" className="btn" disabled={busy} onClick={onCancel}>Cancel</button>
        <button className="btn primary" disabled={busy || !p.title.trim() || !p.text.trim() || !doneWhen.length}>Save</button>
      </div>
    </form>
  );
}

/** The way to the list, below the design and where it was handed in. */
export function PartsCard({ run, runs, onOpen }: { run: Run; runs: Run[]; onOpen: () => void }) {
  const parts = run.parts ?? [];
  const tasks = parts.flatMap((p) => taskOf(runs, run.id, p) ?? []);
  if (!parts.length) return null;
  return (
    <button className="thread-card parts-card" onClick={onOpen}>
      <span className="thread-mark"><ListChecks size={14} aria-hidden /></span>
      <span className="family-text">
        <span className="family-title">{tasks.length ? `${tasks.filter((t) => stateOf(t) === 'Done').length} of ${plural(parts.length, 'part')} done` : `${plural(parts.length, 'part')} to start`}</span>
        <span className="dim">{tasks.length ? 'What became of each' : 'Choose which of them become tasks'}</span>
      </span>
      <ChevronRight size={15} className="run-chev" />
    </button>
  );
}
