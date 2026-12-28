import { expect, test } from 'bun:test';
import { blindModel, fit, picturesIn } from '../src/lib/pictures';
import type { Run } from '../src/lib/types';
import type { Tota } from '../src/lib/useTota';

const clip = (types: string[], ...files: File[]) => ({ types, files }) as unknown as DataTransfer;
const shot = new File(['x'], 'shot.png', { type: 'image/png' });

test('a pasted screenshot counts, a picture of copied text does not', () => {
  expect(picturesIn(clip(['Files'], shot))).toEqual([shot]);
  // An image copied from a web page brings its address along.
  expect(picturesIn(clip(['text/html', 'Files'], shot))).toEqual([shot]);
  // Cells copied from a spreadsheet.
  expect(picturesIn(clip(['text/plain', 'text/html', 'Files'], shot))).toEqual([]);
  expect(picturesIn(clip(['Files'], new File(['x'], 'a.pdf', { type: 'application/pdf' })))).toEqual([]);
});

test('large pictures shrink in shape and small ones stay', () => {
  expect(fit(5120, 2880)).toEqual([2000, 1125]);
  expect(fit(800, 600)).toEqual([800, 600]);
  expect(fit(1, 9000)).toEqual([1, 2000]);
});

test('warns only when the model that gets the picture cannot see it', () => {
  const tota = (config = {}, pi = {}) => ({ config: { agent: '', workspaces: {}, ...config }, pi: { defaultProvider: 'p', defaultModel: 'text', recommended: { p: 'text' }, blind: ['p/text', 'x/y/z'], ...pi } }) as unknown as Tota;
  const run = (model?: string) => ({ model }) as Run;
  expect(blindModel(tota(), null)).toBe('text');
  expect(blindModel(tota({}, { defaultModel: '' }), null)).toBe('text');
  expect(blindModel(tota({}, { defaultModel: 'eyes' }), null)).toBeNull();
  // The task's own model counts, then the project's, then the usual one.
  expect(blindModel(tota(), run('p/eyes'))).toBeNull();
  expect(blindModel(tota({ workspaces: { '/a': { model: 'x/y/z' } } }, { defaultModel: 'eyes' }), null, '/a')).toBe('y/z');
  expect(blindModel(tota({ agent: 'claude-code' }), null)).toBeNull();
  expect(blindModel(tota({ agent: 'claude-code' }), run('p/text'))).toBe('text');
});
