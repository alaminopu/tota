import type { Message } from './types';

/** Commands that end with 1 to say no: nothing found, or not the same. Any other number is an error. */
const ASKS = /^(?:git\s+grep|[efz]?grep|rg|ugrep|diff|cmp|test|\[{1,2})(?:\s|$)/;

/** It ended with 1 because a search at the end found nothing. That is an answer, and nothing went wrong. */
export function saysNo(m: Message): boolean {
  if (m.tool !== 'bash' || m.ok !== false || !/(?:^|\n)Command exited with code 1\s*$/.test(m.output ?? '')) return false;
  // What is in quotes or handed to a command as text has no command of its own.
  const code = m.text.replace(/<<-?\s*(['"]?)(\w+)\1([^\n]*)\n[\s\S]*?\n\s*\2(?=\s|$)/g, '$3').replace(/'[^']*'|"(?:\\.|[^"\\])*"/g, "''");
  const last = code.replace(/\\\n/g, ' ').trim().split(/&&|\|\||[;|\n]/).pop() ?? '';
  // Before &&, with pipefail or when the shell stops at the first error, something else could have ended it.
  return ASKS.test(last.trim()) && !/&&|-\w*o\s+(?:pipefail|errexit)\b|\bset\s[^;\n]*-\w*e/.test(code);
}
