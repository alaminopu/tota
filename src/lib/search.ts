import type { SettingsTab } from '../components/SettingsView';

export type Group = 'Waiting for you' | 'Tasks' | 'Projects' | 'Pull requests and work' | 'Do' | 'Settings';
export interface Found {
  id: string;
  group: Group;
  title: string;
  /** Shown beside it, and searched too. */
  sub?: string;
  /** Other words someone may look for. */
  words?: string;
  /** When it last changed. Newer ones come first. */
  at?: number;
  /** Offered before anything is typed. */
  first?: boolean;
}

const plain = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

/** How well one word fits, or 0. */
function fit(word: string, title: string, rest: string): number {
  const i = title.indexOf(word);
  if (i === 0) return 5;
  if (i > 0) return /[\p{L}\p{N}]/u.test(title[i - 1]) ? 2 : 4;
  return rest.includes(word) ? 1 : 0;
}

export const PER_GROUP = 6;

/** What fits every word that was typed, best first, in groups. */
export function search<T extends Found>(all: T[], typed: string): { group: Group; items: T[] }[] {
  const words = plain(typed).split(/\s+/).filter(Boolean);
  const scored = all.flatMap((e) => {
    if (!words.length) return e.first ? [{ e, n: 0 }] : [];
    const title = plain(e.title);
    const rest = plain(`${e.sub ?? ''} ${e.words ?? ''}`);
    const fits = words.map((w) => fit(w, title, rest));
    return fits.every(Boolean) ? [{ e, n: fits.reduce((a, b) => a + b, 0) / words.length }] : [];
  });
  if (words.length) scored.sort((a, b) => b.n - a.n || (b.e.at ?? 0) - (a.e.at ?? 0));
  const groups = new Map<Group, T[]>();
  for (const { e } of scored) {
    const items = groups.get(e.group) ?? groups.set(e.group, []).get(e.group)!;
    if (items.length < PER_GROUP) items.push(e);
  }
  return [...groups].map(([group, items]) => ({ group, items }));
}

/** What has to be so for a setting to be there. */
export type Only = 'mac' | 'other' | 'slack' | 'key';
/** Every setting by the name on its row, where it is, and what else people call it. Sign-ins and kinds of work come from their own lists. */
export const SETTINGS: [string, SettingsTab, string?, Only?][] = [
  ['Claude Code', 'agent', 'subscription plan sign in max pro'],
  ['Google AI Ultra', 'agent', 'subscription plan sign in gemini'],
  ['Claude API', 'agent', 'key console'],
  ['Provider', 'agent', 'openai anthropic google chatgpt copilot'],
  ['API key', 'agent', 'token', 'key'],
  ['Model', 'agent', 'opus sonnet haiku gpt gemini'],
  ['Thinking', 'agent', 'reasoning effort'],
  ['Workflows', 'workflows', 'steps review test security plan bug feature rounds'],
  ['Workflow for issues', 'automation', 'steps review test'],
  ['Workflow for errors', 'automation', 'steps review test sentry'],
  ['Start work by itself', 'automation', 'autonomous desk instructions prepare'],
  ['Tasks per day', 'automation', 'limit budget'],
  ['Set up new projects', 'automation', 'install', 'mac'],
  ['You are', 'automation', 'slack name mention', 'slack'],
  ['Theme', 'appearance', 'dark light mode color'],
  ['Keep Tota in the menu bar', 'appearance', 'background close window icon', 'mac'],
  ['Keep Tota in the system tray', 'appearance', 'background close window icon', 'other'],
  ['New task from any app', 'appearance', 'shortcut hotkey keyboard'],
  ['When a task finishes or needs me', 'limits', 'notifications sound'],
  ['Dollars per day', 'limits', 'cost spend budget money'],
  ['Steps before asking you', 'limits'],
  ['Tasks at the same time', 'limits', 'parallel concurrent'],
  ['Routine tasks per day', 'limits'],
  ['Ask before editing sensitive files', 'limits', 'secrets env protect'],
  ['Sandbox', 'limits', 'security network'],
];
