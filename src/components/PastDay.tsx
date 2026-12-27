import React from 'react';
import type { Day } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { clock } from '../lib/desk';
import { ACTIONS, money, plural } from '../lib/format';
import { RunRow } from './Today';
import { Empty } from './ui';

export function pastBrief(day: Day | null) {
  if (!day) return '\u00a0';
  if (day.runs.length === 0) return 'Nothing was worked on.';
  const prs = day.moments.filter((m) => m.action === 'open_pr').length;
  return `${[plural(day.runs.length, 'task'), prs > 0 && `${plural(prs, 'pull request')} opened`, day.spentUsd > 0 && `${money(day.spentUsd)} spent`].filter(Boolean).join(', ')}.`;
}

/** What a day looked like: its tasks, and the decisions and messages in the order they happened. */
export default function PastDay({ tota, day, past, onOpen }: { tota: Tota; day: Day | null; past: boolean; onOpen: (id: string) => void }) {
  if (!day) return null;
  // As they are now. One that was deleted since is gone here too.
  const runs = day.runs.flatMap((r) => tota.runs.find((x) => x.id === r.id) ?? []);
  if (!runs.length && !day.moments.length) return <Empty title={past ? 'A quiet day' : 'Nothing here yet'}>{past ? 'No task ran on this day.' : 'Your work will show up here on the day itself.'}</Empty>;
  return (
    <>
      {runs.length > 0 && (
        <div className="group">
          <h2>Tasks</h2>
          {runs.map((r) => (
            <RunRow key={r.id} run={r} tota={tota} onOpen={onOpen} showRepo />
          ))}
        </div>
      )}
      {day.moments.length > 0 && (
        <div className="group">
          <h2>What happened</h2>
          <ol className="moments">
            {day.moments.map((m, i) => (
              <li key={i}>
                <span className="moment-time">{clock(m.at)}</span>
                <span className="moment-text">
                  <strong>{ACTIONS[m.action] ?? m.action}</strong>{' '}
                  {m.runId && runs.some((r) => r.id === m.runId) ? (
                    <button className="link" onClick={() => onOpen(m.runId!)}>
                      {m.detail || 'Open task'}
                    </button>
                  ) : (
                    m.detail
                  )}
                </span>
              </li>
            ))}
          </ol>
        </div>
      )}
    </>
  );
}
