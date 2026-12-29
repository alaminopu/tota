import React from 'react';
import { Coins, GitPullRequest, History, ListChecks } from 'lucide-react';
import type { Day, Run } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { clock } from '../lib/desk';
import { ACTIONS, linkName, money, plural } from '../lib/format';
import { ActionIcon, Bit, Bits, Head } from './marks';
import { RunRow } from './Today';
import { Empty, openLink } from './ui';

/** The day's tasks as they are now. One that was deleted since is gone here too. */
const runsOf = (day: Day, all: Run[]) => day.runs.flatMap((r) => all.find((x) => x.id === r.id) ?? []);

export function PastBrief({ day, all }: { day: Day | null; all: Run[] }) {
  if (!day) return <>{'\u00a0'}</>;
  const runs = runsOf(day, all).length;
  const prs = day.moments.filter((m) => m.action === 'open_pr').length;
  if (!runs && !prs && !(day.spentUsd > 0)) return <>{day.moments.length > 0 ? 'What happened that day.' : 'Nothing was worked on.'}</>;
  return (
    <Bits>
      {runs > 0 && <Bit icon={ListChecks} tone="blue" name="Tasks">{plural(runs, 'task')}</Bit>}
      {prs > 0 && <Bit icon={GitPullRequest} tone="sage" name="Opened">{plural(prs, 'pull request')}</Bit>}
      {day.spentUsd > 0 && <Bit icon={Coins} tone="amber" name="Spent">{money(day.spentUsd)}</Bit>}
    </Bits>
  );
}

/** What a day looked like: its tasks, and the decisions and messages in the order they happened. */
export default function PastDay({ tota, day, past, onOpen }: { tota: Tota; day: Day | null; past: boolean; onOpen: (id: string) => void }) {
  if (!day) return null;
  const runs = runsOf(day, tota.runs);
  if (!runs.length && !day.moments.length) return <Empty title={day.spentUsd > 0 ? 'Nothing left to show' : past ? 'A quiet day' : 'Nothing here yet'}>{day.spentUsd > 0 ? 'The tasks from this day were deleted.' : past ? 'No task ran on this day.' : 'Your work will show up here on the day itself.'}</Empty>;
  return (
    <>
      {runs.length > 0 && (
        <div className="group">
          <Head icon={ListChecks} tone="blue" count={runs.length}>Tasks</Head>
          {runs.map((r) => (
            <RunRow key={r.id} run={r} tota={tota} onOpen={onOpen} showRepo showCost />
          ))}
        </div>
      )}
      {day.moments.length > 0 && (
        <div className="group">
          <Head icon={History} tone="violet">What happened</Head>
          <ol className="moments">
            {day.moments.map((m, i) => (
              <li key={i}>
                <span className="moment-time">{clock(m.at)}</span>
                <ActionIcon action={m.action} />
                <span className="moment-text">
                  <strong>{ACTIONS[m.action] ?? m.action}</strong>{' '}
                  {m.runId && runs.some((r) => r.id === m.runId) ? (
                    <button className="link" onClick={() => onOpen(m.runId!)}>
                      {linkName(m.detail) ?? (m.detail || 'Open task')}
                    </button>
                  ) : linkName(m.detail) ? (
                    <button className="link" onClick={() => openLink(m.detail)}>{linkName(m.detail)}</button>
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
