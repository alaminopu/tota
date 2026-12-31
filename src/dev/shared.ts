/** Sample workflows that a project shares. */
import type { Shared, Workflow } from '../lib/types';

const flow = (id: string, name: string, more: Partial<Workflow>): Workflow => ({ id: `project:${id}`, name, start: 'plan', notes: '', test: true, reviews: [{ id: 'review', name: 'Review', notes: '', model: '' }], rounds: 3, ...more });

const security = { id: 'security', name: 'Security', notes: 'Look only for security problems. Who can reach the new code without the right to?\nCan input from outside end up in a query, a command or a page?', model: 'anthropic/claude-sonnet' };
const careful = flow('careful', 'Careful', { notes: 'Read docs/payments.md first.\nKeep the changelog up to date.', reviews: [security] });
const newer = { ...careful, notes: 'Read docs/payments.md first.\nAdd a line to CHANGELOG.md under Unreleased, in the words of a shopper.', reviews: [{ ...security, model: 'openai/gpt-5-pro' }, { id: 'review', name: 'Review', notes: '', model: '' }], rounds: 2 };
const release = flow('release', 'Release', { notes: 'Bump the version and write the release notes.' });
const database = flow('database', 'Database change', {
  notes: 'Never edit a migration that is already merged.\nWrite how to go back.',
  reviews: [{ id: 'data', name: 'Data', notes: 'Run the migration on a copy with a million rows. Does it lock a table for longer than a second?', model: 'openai/gpt-5-pro' }],
});

export const sharedFor = (state: string): Shared => ({
  there: state === 'broken' || state === 'used' ? [careful, release] : [release, newer, database],
  agreed: [careful, release],
  no: {},
  wrong: state === 'broken' ? 'It is not a list of workflows: expected `,` or `]` at line 14 column 5.' : '',
});
