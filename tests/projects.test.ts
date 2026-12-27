import { expect, test } from 'bun:test';
import { MAX_PROJECTS, withProject } from '../src/lib/projects';

test('picking a project does not move it', () => {
  expect(withProject(['/a', '/b', '/c'], '/b', '/b')).toEqual(['/a', '/b', '/c']);
});

test('a new project goes first, and the list has a limit', () => {
  expect(withProject(['/a'], '/b', '/b')).toEqual(['/b', '/a']);
  const full = Array.from({ length: MAX_PROJECTS }, (_, i) => `/${i}`);
  expect(withProject(full, '/new', '/new')).toHaveLength(MAX_PROJECTS);
});

test('a folder inside a repository becomes that repository, once', () => {
  expect(withProject(['/repo', '/repo/src'], '/repo/src', '/repo')).toEqual(['/repo']);
  expect(withProject(['/a', '/repo/src'], '/repo/src', '/repo')).toEqual(['/a', '/repo']);
  expect(withProject(['/a'], '/repo/src', '/repo')).toEqual(['/repo', '/a']);
});
