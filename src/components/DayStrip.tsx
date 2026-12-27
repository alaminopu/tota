import React, { useMemo } from 'react';
import { ChevronLeft, ChevronRight } from 'lucide-react';
import type { Run } from '../lib/types';
import { dayKey, fromKey, moveDay, weekOf } from '../lib/desk';

/** A week to move through. The bar under a day shows how much was worked on. */
export default function DayStrip({ day, today, runs, onDay }: { day: string; today: string; runs: Run[]; onDay: (key: string) => void }) {
  const busy = useMemo(() => {
    const n: Record<string, number> = {};
    for (const r of runs) for (const k of new Set([dayKey(r.createdAt), dayKey(r.updatedAt)])) n[k] = (n[k] ?? 0) + 1;
    return n;
  }, [runs]);
  return (
    <div className="day-strip" role="group" aria-label="Days">
      {day !== today && (
        <button className="btn small" onClick={() => onDay(today)}>
          Today
        </button>
      )}
      <button className="btn icon small" aria-label="The week before" onClick={() => onDay(moveDay(day, -7))}>
        <ChevronLeft size={14} />
      </button>
      {weekOf(day).map((k) => {
        const d = fromKey(k);
        const n = busy[k] ?? 0;
        return (
          <button
            key={k}
            className={`day ${k === today ? 'today' : ''}`}
            aria-current={k === day ? 'date' : undefined}
            aria-label={`${d.toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'long' })}${n ? `, ${n} task${n === 1 ? '' : 's'}` : ''}`}
            onClick={() => onDay(k)}
          >
            <span className="day-name">{d.toLocaleDateString([], { weekday: 'narrow' })}</span>
            <span className="day-number">{d.getDate()}</span>
            <span className="day-busy" style={{ width: n && Math.min(14, 4 + n * 2) }} />
          </button>
        );
      })}
      <button className="btn icon small" aria-label="The week after" onClick={() => onDay(moveDay(day, 7))}>
        <ChevronRight size={14} />
      </button>
    </div>
  );
}
