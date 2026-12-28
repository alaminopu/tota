import { expect, test } from 'bun:test';
import React from 'react';
import { RunRow } from '../src/components/Today';
import type { Run } from '../src/lib/types';
import type { Tota } from '../src/lib/useTota';

/** Every status a row can have, folded in place or not. */
test('a click on a task always opens it, and only the arrow folds', () => {
  for (const status of ['queued', 'running', 'waiting', 'review', 'done', 'stopped', 'error'] as const)
    for (const folds of [false, true]) {
      const did: string[] = [];
      const run = { id: 'r', title: 'T', mode: 'code', status, gates: [], filesChanged: 0 } as unknown as Run;
      const row = RunRow({ run, tota: {} as Tota, onOpen: (id) => did.push(id), onFold: folds ? () => did.push('fold') : undefined });
      const buttons = React.Children.toArray(row.props.children).filter((c) => React.isValidElement(c) && c.type === 'button') as React.ReactElement<{ onClick: () => void }>[];
      buttons.forEach((b) => b.props.onClick());
      expect(did).toEqual(folds ? ['r', 'fold'] : ['r']);
    }
});
