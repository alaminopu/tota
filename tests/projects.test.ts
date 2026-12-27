import { expect, test } from 'bun:test';
import { homeOf, MAX_PROJECTS, projectFor, retie, tied, withProject } from '../src/lib/projects';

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

test('work goes to the project it belongs to', () => {
  const homes = { ENG: '/a', '#web': '/a', slack: '/b', OLD: '' };
  expect([projectFor(homes, 'linear', 'ENG-1'), projectFor(homes, 'linear', 'OLD-1'), projectFor(homes, 'linear', 'X-1')]).toEqual(['/a', '', undefined]);
  expect([projectFor(homes, 'slack', '#Web'), projectFor(homes, 'slack', '#other')]).toEqual(['/a', '/b']);
  // A removed project's channel stays its own, until you choose another project for it.
  expect([projectFor({ '#web': '', slack: '/b' }, 'slack', '#web'), homeOf({ '#web': '' }, 'slack', '#Web'), homeOf({}, 'slack', '#web')]).toEqual(['', '#web', 'slack']);
});

test('a project gets exactly the teams and channels written down', () => {
  const homes = { ENG: '/a', OPS: '/b', '#web': '/a', slack: '/a' };
  expect(retie(homes, '/a', 'team', 'eng, ops')).toEqual({ homes: { ...homes, OPS: '/a' }, moved: ['OPS'] });
  expect(retie(homes, '/a', 'team', ' ').homes).toEqual({ OPS: '/b', '#web': '/a', slack: '/a' });
  const { homes: next, moved } = retie(homes, '/a', 'channel', '#Shop web,,#');
  expect([tied(next, '/a', 'channel'), tied(next, '/a', 'team'), moved]).toEqual([['#shop', '#web'], ['ENG'], []]);
});

test('a Jira project is not the Linear team of the same name', () => {
  const homes = { ENG: '/a', 'jira:ENG': '/b' };
  expect([projectFor(homes, 'linear', 'ENG-1'), projectFor(homes, 'jira', 'ENG-1')]).toEqual(['/a', '/b']);
  expect(retie(homes, '/a', 'jira', 'eng, shop')).toEqual({ homes: { ENG: '/a', 'jira:ENG': '/a', 'jira:SHOP': '/a' }, moved: ['jira:ENG'] });
  expect([tied(homes, '/a', 'team'), tied(homes, '/b', 'jira'), tied(homes, '/b', 'team')]).toEqual([['ENG'], ['jira:ENG'], []]);
});
