import type { Firing, Routine, Run } from './types';
import { isActive, needsYou, statusText } from './format';

export type How = 'ok' | 'needs' | 'works' | 'failed' | 'stopped';
export interface Past {
  key: string;
  at: number;
  how: How;
  title: string;
  /** What came of it, in a few words. */
  text: string;
  run?: Run;
  times: number;
}

const ENDED: Partial<Record<Run['status'], [How, string]>> = { error: ['failed', 'Failed'], stopped: ['stopped', 'Stopped'], done: ['ok', 'Done'] };

function ofRun(r: Run): Past {
  const how: How = r.status === 'error' ? 'failed' : r.status === 'stopped' ? 'stopped' : needsYou(r) ? 'needs' : isActive(r.status) ? 'works' : 'ok';
  return { key: r.id, at: r.createdAt, how, title: r.title, text: statusText(r), run: r, times: 1 };
}

/** What a routine did, newest first. Tasks from before it kept a history are in there too. */
export function pastOf(routine: Routine, runs: Run[]): Past[] {
  const mine = new Map(runs.filter((r) => r.routineId === routine.id).map((r) => [r.id, r]));
  const past = (routine.history ?? []).map((f: Firing): Past => {
    const run = f.runId ? mine.get(f.runId) : undefined;
    if (run) {
      mine.delete(run.id);
      return ofRun(run);
    }
    if (f.error) return { key: `e${f.at}`, at: f.at, how: 'failed', title: 'Could not start', text: f.error, times: f.times };
    const [how, text] = (f.ended && ENDED[f.ended]) || (['stopped', 'Waited for you'] as const);
    return { key: f.runId ?? `${f.at}`, at: f.at, how, title: f.title, text: `${text}, then deleted`, times: 1 };
  });
  return [...past, ...[...mine.values()].map(ofRun)].sort((a, b) => b.at - a.at);
}

/** When a schedule starts next. Nothing for the others, which wait for something to happen. */
export function nextRun(r: Routine, now = Date.now()): number | null {
  if (!r.enabled || r.trigger.kind !== 'schedule') return null;
  const since = r.lastFiredAt || r.createdAt;
  if (r.trigger.everyMinutes > 0) return Math.max(now, since + Math.max(5, r.trigger.everyMinutes) * 60_000);
  const [h, m] = r.trigger.dailyAt.split(':').map(Number);
  if (!Number.isFinite(h) || !Number.isFinite(m)) return null;
  const at = new Date(now);
  at.setHours(h, m, 0, 0);
  // Today's is still to come, or was missed and starts at the next look.
  if (since < at.getTime()) return Math.max(now, at.getTime());
  at.setDate(at.getDate() + 1);
  at.setHours(h, m, 0, 0);
  return at.getTime();
}

export function whenNext(at: number, now = Date.now()) {
  if (at - now < 60_000) return 'in a moment';
  if (at - now < 3_600_000) return `in ${Math.round((at - now) / 60_000)} min`;
  const next = new Date(now);
  next.setDate(next.getDate() + 1);
  const time = new Date(at).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
  const day = new Date(at).toDateString();
  if (day === new Date(now).toDateString()) return `at ${time}`;
  if (day === next.toDateString()) return `tomorrow at ${time}`;
  return `${new Date(at).toLocaleDateString([], { weekday: 'short', day: 'numeric', month: 'short' })} at ${time}`;
}
