import React, { useState } from 'react';
import { AlertTriangle, Check, ChevronRight, Users, X } from 'lucide-react';
import type { Workflow } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { changesOf, linesOf, MAIN_FILE, sharedList, type SharedItem } from '../lib/flow';
import { baseName } from '../lib/format';
import { ChangeRows } from './ChangeCard';
import { StepChips } from './Flow';
import { Head, Hint } from './marks';
import { modelOptions } from './ProjectSettings';
import { Tile } from './ui';

export const SHARED_ROW = 'Workflows this project shares';

/** On Today and on a project's page: something it shares waits for a yes. */
export function SharedNotice({ tota, paths, onLook }: { tota: Tota; paths: string[]; onLook: (path: string) => void }) {
  return paths.map((path) => {
    const asks = sharedList(tota.shared?.[path]).filter((i) => i.state === 'asks');
    if (!asks.length) return null;
    const one = asks.length === 1 ? (asks[0].now ?? asks[0].used)!.name : null;
    return (
      <div key={path} className="notice">
        <Tile icon={Users} tone="blue" />
        <div>
          <strong>
            {baseName(path)} {asks.every((i) => i.used) ? 'changed' : 'shares'} {one ? `the workflow “${one}”` : `${asks.length} workflows you haven’t looked at`}
          </strong>
          <div>Tasks only use what you have looked at and said yes to.</div>
        </div>
        <button className="btn primary" onClick={() => onLook(path)}>
          Look at {one ? 'it' : 'them'}
        </button>
      </div>
    );
  });
}

/** In the project's settings: what it shares, and the user's word on each. */
export default function SharedWorkflows({ tota, path }: { tota: Tota; path: string }) {
  const shared = tota.shared?.[path];
  if (!shared) return null;
  return (
    <div data-setting={SHARED_ROW}>
      <Head icon={Users} tone="blue">
        {SHARED_ROW}
        <Hint about="shared workflows">From {MAIN_FILE} on the main branch, as it was last fetched. Other people can write it, and it steers the agent, so tasks only use what you said yes to. It never lets a task do more.</Hint>
      </Head>
      {shared.wrong && (
        <div className="warn" role="status">
          <AlertTriangle size={14} />
          <span>
            {MAIN_FILE} on the main branch can’t be used. {shared.wrong}
            {shared.agreed.length > 0 && ' Tasks keep the workflows you agreed to.'}
          </span>
        </div>
      )}
      {sharedList(shared).map((i) => (
        <Item key={i.id} tota={tota} path={path} item={i} />
      ))}
    </div>
  );
}

function Item({ tota, path, item }: { tota: Tota; path: string; item: SharedItem }) {
  const { id, now, used, state } = item;
  const [busy, setBusy] = useState(false);
  const { name } = (now ?? used)!;
  const answer = async (yes: boolean, shown = now) => {
    setBusy(true);
    // With what is on the screen, so that a yes can't be for anything else.
    await tota.attempt(() => api.answerShared(path, id, shown, yes));
    setBusy(false);
  };
  const [title, no, yes] =
    state === 'used' ? [name, 'Stop using it', null]
    : !now ? [`“${name}” is no longer shared. Stop using it?`, 'Keep it', 'Stop using it']
    : used ? [`“${name}” changed. Use the new version?`, 'Keep the old one', 'Use the new one']
    : [`Use “${name}” in this project?`, 'Don’t use it', 'Use it'];
  const body = (
    <div className="gate-body">
      {state !== 'used' && now && used ? (
        <>
          <Different was={used} now={now} />
          <details className="exact">
            <summary>
              <ChevronRight size={12} aria-hidden />
              The whole new version
            </summary>
            <About tota={tota} w={now} />
          </details>
        </>
      ) : (
        <About tota={tota} w={(now ?? used)!} />
      )}
      <div className="gate-actions">
        {state !== 'used' && now && used && (
          <button className="btn" disabled={busy} title="Neither the old version nor the new one" onClick={() => void answer(false, used)}>
            Stop using it
          </button>
        )}
        {state !== 'refused' && (
          <button className="btn no" disabled={busy} onClick={() => void answer(false)}>
            <X size={14} />
            {no}
          </button>
        )}
        {yes && (
          <button className="btn yes" disabled={busy} onClick={() => void answer(true)}>
            <Check size={14} />
            {yes}
          </button>
        )}
      </div>
    </div>
  );
  if (state === 'asks')
    return (
      <section className="gate shared" aria-label={title}>
        <div className="gate-head">
          <span className="gate-icon tone-blue"><Users size={15} /></span>
          <div className="gate-title">{title}</div>
        </div>
        {body}
      </section>
    );
  return (
    <details className="gate shared settled">
      <summary className="gate-head">
        <ChevronRight size={14} aria-hidden />
        <div className="gate-title">{name}</div>
        <div className="gate-sub">{state === 'used' ? 'You agreed to it' : used ? 'You kept an older version' : 'You said no'}</div>
      </summary>
      {body}
    </details>
  );
}

/** All that is in one. As plain text, because formatting could hide some of it. */
export function About({ tota, w }: { tota: Tota; w: Workflow }) {
  const missing = (model: string) => !!model && !!tota.pi && !modelOptions(tota).some((m) => m.value === model);
  return (
    <div className="shared-about">
      <StepChips w={w} />
      <dl className="args">
        <div>
          <dt>Instructions</dt>
          <dd>{w.notes || <span className="dim">None</span>}</dd>
        </div>
        {w.reviews.map((r) => (
          <div key={r.id}>
            <dt>{r.name}</dt>
            <dd>
              {r.notes || 'Checks everything.'}
              <span className="shared-model">
                Model: {r.model || 'the task’s own'}
                {missing(r.model) && <span className="warn-text">. Not available here, so the task’s own is used</span>}
              </span>
            </dd>
          </div>
        ))}
        {w.reviews.length === 0 && (
          <div>
            <dt>Reviews</dt>
            <dd className="warn-text">None. No other agent looks at the change.</dd>
          </div>
        )}
        <div>
          <dt>Goes back to fix</dt>
          <dd>{w.rounds === 1 ? 'Once' : `Up to ${w.rounds} times`}</dd>
        </div>
      </dl>
    </div>
  );
}

/** What is different from the version the user agreed to. */
export function Different({ was, now }: { was: Workflow; now: Workflow }) {
  const all = changesOf(was, now);
  return (
    <>
      {all.length === 0 && <p>It reads the same. Only names inside the file changed.</p>}
      <ChangeRows c={{ area: 'settings', rows: all.filter((r) => !r.long).map((r) => ({ at: '', ...r })), text: '', was: '' }} />
      {all.filter((r) => r.long).map((r, i) => {
        const { gone, added } = linesOf(r.from, r.to);
        return (
          <div key={i} className="text-diff">
            <strong>{r.name}</strong>
            {gone && <del>{gone}</del>}
            {added && <ins>{added}</ins>}
            {!gone && !added && <span className="dim">Only empty lines are different.</span>}
          </div>
        );
      })}
    </>
  );
}
