export const MAX_PROJECTS = 8;

/**
 * The project list after opening `asked`, which turned out to be `found`: a folder inside a git
 * repository opens the whole repository. The order stays, so a project never moves when you pick it.
 */
export function withProject(list: string[], asked: string, found: string): string[] {
  const next = [...new Set(list.map((p) => (p === asked ? found : p)))];
  return next.includes(found) ? next : [found, ...next].slice(0, MAX_PROJECTS);
}

type Homes = Record<string, string>;

/**
 * The project a Linear issue (`ENG-103`) or Slack message (`#eng`) belongs to, or nothing. Empty when its project
 * was removed. The engine decides the same way.
 */
export const projectFor = (homes: Homes, kind: string, label: string): string | undefined => homes[homeOf(homes, kind, label)];

/** What that is saved under: a team, a channel of its own, or all of Slack. */
export const homeOf = (homes: Homes, kind: string, label: string) => (kind !== 'slack' ? label.split('-')[0] : label.toLowerCase() in homes ? label.toLowerCase() : 'slack');

export type Tie = 'team' | 'channel';
const tieOf = (key: string): Tie | null => (key.startsWith('#') ? 'channel' : key === 'slack' ? null : 'team');

/** The Linear teams or Slack channels that belong to a project. */
export const tied = (homes: Homes, path: string, tie: Tie) => Object.keys(homes).filter((k) => tieOf(k) === tie && homes[k] === path).sort();

/** Gives a project exactly the teams or channels written in `text`. `moved` had another project before. */
export function retie(homes: Homes, path: string, tie: Tie, text: string): { homes: Homes; moved: string[] } {
  const keys = text
    .split(/[\s,]+/)
    .map((k) => (tie === 'channel' ? `#${k.replace(/^#/, '').toLowerCase()}` : k.toUpperCase()))
    .filter((k) => k && k !== '#');
  const moved = keys.filter((k) => homes[k] && homes[k] !== path);
  const kept = Object.entries(homes).filter(([k, p]) => !(tieOf(k) === tie && p === path));
  return { homes: Object.fromEntries([...kept, ...keys.map((k) => [k, path])]), moved };
}
