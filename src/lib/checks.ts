import type { Message } from './types';

const CHECK = /\b(test|tests|jest|vitest|pytest|rspec|lint|eslint|tsc|typecheck|clippy|build|check|mypy|ruff)\b/i;
const nth = (n: number) => `${n}${n % 100 >= 11 && n % 100 <= 13 ? 'th' : (['th', 'st', 'nd', 'rd'][n % 10] ?? 'th')}`;

export interface CheckRun {
  id: string;
  command: string;
  /** How it went the last time. */
  ok: boolean;
  /** How often it took, if more than once. */
  note?: string;
}

/** The checks Tota saw run, each command once, as it ended up. */
export function checksIn(messages: Message[]): CheckRun[] {
  const by = new Map<string, { id: string; went: boolean[] }>();
  for (const m of messages) {
    // Tota runs the project's own check, whatever that is called.
    if (m.ok === undefined || m.ok === null || !(m.tool === 'check' || (m.tool === 'bash' && CHECK.test(m.text)))) continue;
    const command = m.text.trim();
    const was = by.get(command)?.went ?? [];
    // In the order they last ran.
    by.delete(command);
    by.set(command, { id: m.id, went: [...was, m.ok] });
  }
  return [...by].map(([command, { id, went }]) => {
    const ok = went[went.length - 1];
    const failed = went.filter((w) => !w).length;
    const note = ok ? (failed ? `passed on the ${nth(went.lastIndexOf(false) + 2)} try` : undefined) : went.length > 1 ? `failed ${failed} of ${went.length} times` : undefined;
    return { id, command: command.split('\n')[0], ok, note };
  });
}
