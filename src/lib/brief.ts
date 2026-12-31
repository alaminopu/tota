import { fromKey, moveDay } from './desk';
import type { Brief } from './types';

/** A day as you would call it today. */
export function dayName(day: string, today: string) {
  if (day === today) return 'Today';
  if (day === moveDay(today, -1)) return 'Yesterday';
  const far = day < moveDay(today, -6);
  return fromKey(day).toLocaleDateString([], { weekday: 'long', ...(far && { day: 'numeric', month: 'long' }) });
}

/** What is left to get back to. */
export const openOnes = (b: Brief) => b.followUps.filter((n) => !n.doneAt).length;
