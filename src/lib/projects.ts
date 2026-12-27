export const MAX_PROJECTS = 8;

/**
 * The project list after opening `asked`, which turned out to be `found`: a folder inside a git
 * repository opens the whole repository. The order stays, so a project never moves when you pick it.
 */
export function withProject(list: string[], asked: string, found: string): string[] {
  const next = [...new Set(list.map((p) => (p === asked ? found : p)))];
  return next.includes(found) ? next : [found, ...next].slice(0, MAX_PROJECTS);
}
