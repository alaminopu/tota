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
 * The project a Linear or Jira issue (`ENG-103`), Sentry error (`SHOP-4F`) or Slack message (`#eng`) belongs to, or nothing. Empty when its project
 * was removed. The engine decides the same way.
 */
export const projectFor = (homes: Homes, kind: string, label: string): string | undefined => homes[homeOf(homes, kind, label)];

/** What that is saved under: a Linear team, a Jira or Sentry project, a channel of its own, or all of Slack. */
export const homeOf = (homes: Homes, kind: string, label: string) => (kind === 'jira' ? `jira:${label.split('-')[0]}` : kind === 'sentry' ? `sentry:${label.replace(/-[^-]*$/, '').toLowerCase()}` : kind !== 'slack' ? label.split('-')[0] : label.toLowerCase() in homes ? label.toLowerCase() : 'slack');

export type Tie = 'team' | 'jira' | 'sentry' | 'channel';
const tieOf = (key: string): Tie | null => (key.startsWith('#') ? 'channel' : key.startsWith('jira:') ? 'jira' : key.startsWith('sentry:') ? 'sentry' : key === 'slack' ? null : 'team');

/** What one is called on screen. */
export const homeName = (key: string) => (key === 'slack' ? 'Slack messages' : key.startsWith('#') ? `Slack channel ${key}` : key.startsWith('jira:') ? `Jira project ${key.slice(5)}` : key.startsWith('sentry:') ? `Sentry project ${key.slice(7)}` : `Linear team ${key}`);
/** What a person types for one. */
export const shortKey = (key: string) => key.replace(/^(jira|sentry):/, '');

/** The Linear teams, Jira or Sentry projects or Slack channels that belong to a project. */
export const tied = (homes: Homes, path: string, tie: Tie) => Object.keys(homes).filter((k) => tieOf(k) === tie && homes[k] === path).sort();

/** Gives a project exactly the teams or channels written in `text`. `moved` had another project before. */
export function retie(homes: Homes, path: string, tie: Tie, text: string): { homes: Homes; moved: string[] } {
  const keys = text
    .split(/[\s,]+/)
    .map((k) => (tie === 'channel' ? `#${k.replace(/^#/, '').toLowerCase()}` : tie === 'jira' ? `jira:${k.toUpperCase()}` : tie === 'sentry' ? `sentry:${k.toLowerCase()}` : k.toUpperCase()))
    .filter((k) => k && k !== '#' && k !== 'jira:' && k !== 'sentry:');
  const moved = keys.filter((k) => homes[k] && homes[k] !== path);
  const kept = Object.entries(homes).filter(([k, p]) => !(tieOf(k) === tie && p === path));
  return { homes: Object.fromEntries([...kept, ...keys.map((k) => [k, path])]), moved };
}
