import type { Flow, Run } from './types';
import { isActive } from './format';

/** Its workflow, once there is something to show. A question that changed nothing went through none. */
export function flowOf(run: Run): Flow | null {
  const f = run.flow;
  if (!f?.steps.length) return null;
  const begun = isActive(run.status) || f.goals.length > 0 || run.filesChanged > 0 || f.steps.some((s) => s.state === 'done');
  return begun ? f : null;
}

/** The step that need not be waited for, as the button calls it. */
export function canSkip(run: Run): 'the tests' | 'the review' | null {
  if (!isActive(run.status)) return null;
  const now = run.flow?.steps.find((s) => s.state === 'now' && (s.id === 'test' || s.id === 'review'));
  return now ? (now.id === 'test' ? 'the tests' : 'the review') : null;
}

/** For the pull request: what was checked, point by point. The same as `proof` in flow.rs. */
export function proofOf(f: Flow | null | undefined): string {
  const lines = (f?.goals ?? [])
    .filter((g) => g.met)
    .map((g) => `- ${{ yes: '✅', no: '❌', unsure: '⚪ Not checked:', '': '' }[g.met]} ${g.text}${g.proof ? `. ${g.proof.split(/\s+/).join(' ')}` : ''}`);
  return lines.length ? `**Checked by a second agent**\n${lines.join('\n')}` : '';
}
