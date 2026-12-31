/** What an agent would keep of the sample data's last day. */
import { fromKey, moveDay } from '../lib/desk';
import type { Brief, Desk, Note, Run } from '../lib/types';

/** The weekday before, as nothing happens on a weekend here. */
export function lastDay(day: string): string {
  const before = moveDay(day, -1);
  return [0, 6].includes(fromKey(before).getDay()) ? lastDay(before) : before;
}

export function briefFor(brief: Brief, desk: Desk, runs: Run[]): Brief {
  const run = (id: string): Note['from'] => {
    const r = runs.find((x) => x.id === id)!;
    return { key: id, kind: 'task', title: r.title, url: r.pr?.url ?? r.source?.url ?? '', workspace: r.workspace, source: r.source };
  };
  const item = (title: string): Note['from'] => {
    const { key, kind, title: whole, url, workspace, source } = [...desk.items, ...desk.open].find((i) => i.title.startsWith(title))!;
    return { key, kind, title: whole, url, workspace, source };
  };
  let n = 0;
  const note = (kind: Note['kind'], text: string, from: Note['from'], more: Partial<Note> = {}): Note => ({ id: `note-${++n}`, kind, text, who: '', from, day: brief.day, at: Date.now(), ...more });
  return {
    ...brief,
    recap: 'Webhooks now retry with backoff, and the pull request is open. You also reviewed saved carts, which need an owner check before they can go out.',
    decisions: [
      note('decision', 'A webhook that fails is tried for 24 hours, then the shop owner gets an email', run('pr')),
      note('decision', 'Saved carts are deleted after 90 days', item('Add saved carts')),
    ],
    followUps: [
      note('follow_up', 'Send Noor the Dutch texts for the checkout', item('Translate the checkout'), { who: 'Noor', day: lastDay(brief.day) }),
      note('follow_up', 'Tell Sam once the receipt email shows the right total', run('reply'), { who: 'Sam' }),
      note('follow_up', 'Answer Raj whether slow payments need an alert', item('That fixed it'), { who: 'Raj' }),
      note('follow_up', 'Pick a date for the new capacity numbers', item('Capacity model'), { doneAt: Date.now() }),
    ],
  };
}
