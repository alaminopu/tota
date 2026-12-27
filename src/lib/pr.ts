import type { FileChange, Run } from './types';

/** Whether an address is a pull request Tota can show. */
export const isPr = (url?: string | null): url is string => !!url && /^https:\/\/[^/]+\/[^/]+\/[^/]+\/pull\/\d+/.test(url);

/** The changed file an agent meant. It may leave out leading folders, or write them its own way. */
export function findFile(files: FileChange[], path: string): FileChange | undefined {
  const p = path.replace(/^(?:\.\/|\/)+/, '');
  const ends = files.filter((f) => f.path.endsWith(`/${p}`) || p.endsWith(`/${f.path}`));
  return files.find((f) => f.path === p) ?? (ends.length === 1 ? ends[0] : undefined);
}

/** The newest review of a pull request. Tasks are listed newest first. */
export const reviewOf = (runs: Run[], url: string) => runs.find((r) => r.mode === 'review' && r.source?.url === url);

/** A file on GitHub at the commit being read. */
export const fileLink = (pr: string, sha: string) => (path: string, line?: number | null) =>
  `${pr.replace(/\/pull\/\d+.*$/, '')}/blob/${sha}/${path.split('/').map(encodeURIComponent).join('/')}${line ? `#L${line}` : ''}`;
