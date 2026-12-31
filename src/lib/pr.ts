import type { FileChange, Run, Source } from './types';

/** GitLab's kind of pull request. */
export const isMr = (url?: string | null) => /^https:\/\/[^/]+\/.+\/-\/merge_requests\/\d+/.test(url ?? '');
/** The service an address is on. */
export const hostOf = (url?: string | null) => (url?.includes('/-/') ? 'GitLab' : 'GitHub');
/** How a pull request is written there: `PR #4` or `MR !4`. */
export const prLabel = (url: string, number: number | string) => (isMr(url) ? `MR !${number}` : `PR #${number}`);

/** A pull request as a source, all from its address. */
export function pullOf(url: string): Source {
  const id = /\/(?:pull|merge_requests)\/(\d+)/.exec(url)?.[1] ?? '';
  return { kind: isMr(url) ? 'gitlab' : 'github', id, label: prLabel(url, id), url };
}

/** Whether an address is a pull request Tota can show. */
export const isPr = (url?: string | null): url is string => !!url && (isMr(url) || /^https:\/\/[^/]+\/[^/]+\/[^/]+\/pull\/\d+/.test(url));

/** The changed file an agent meant. It may leave out leading folders, or write them its own way. */
export function findFile(files: FileChange[], path: string): FileChange | undefined {
  const p = path.replace(/^(?:\.\/|\/)+/, '');
  const ends = files.filter((f) => f.path.endsWith(`/${p}`) || p.endsWith(`/${f.path}`));
  return files.find((f) => f.path === p) ?? (ends.length === 1 ? ends[0] : undefined);
}

/** The newest review of a pull request. Tasks are listed newest first. */
export const explainedBy = (runs: Run[], url: string) => runs.find((r) => r.mode === 'ask' && r.source?.url === url && r.title.startsWith('Explain '));
export const reviewOf = (runs: Run[], url: string) => runs.find((r) => r.mode === 'review' && r.source?.url === url);

/** A file on GitHub or GitLab at the commit being read. */
export const fileLink = (pr: string, sha: string) => (path: string, line?: number | null) =>
  `${pr.replace(/\/(pull|merge_requests)\/\d+.*$/, '')}/blob/${sha}/${path.split('/').map(encodeURIComponent).join('/')}${line ? `#L${line}` : ''}`;
