import React, { useState } from 'react';
import { money } from '../lib/format';

const DAYS = 30;
const HEIGHT = 96;

/** Round the top of the scale up to a value that reads well. */
function niceMax(v: number) {
  if (v <= 0) return 1;
  const p = 10 ** Math.floor(Math.log10(v));
  return [1, 2, 5, 10].map((m) => m * p).find((m) => m >= v)!;
}

/** What tasks cost per day over the last 30 days. */
export default function SpendChart({ spend }: { spend: Record<string, number> }) {
  const [at, setAt] = useState<number | null>(null);
  const [table, setTable] = useState(false);
  const days = Array.from({ length: DAYS }, (_, i) => {
    const d = new Date();
    d.setHours(12, 0, 0, 0);
    d.setDate(d.getDate() - (DAYS - 1 - i));
    return { usd: spend[d.toLocaleDateString('sv')] ?? 0, label: d.toLocaleDateString([], { month: 'short', day: 'numeric' }) };
  });
  const total = days.reduce((n, d) => n + d.usd, 0);
  if (total === 0) return null;
  const max = niceMax(Math.max(...days.map((d) => d.usd)));
  const on = at === null ? null : days[at];

  return (
    <div className="group card">
      <div className="card-head">
        <h2>Spending per day</h2>
        <button className="link-btn" onClick={() => setTable(!table)}>
          {table ? 'Show chart' : 'Show table'}
        </button>
      </div>
      <div className="card-body">
        {table ? (
          <table className="spend-table">
            <thead>
              <tr>
                <th>Day</th>
                <th>Spent</th>
              </tr>
            </thead>
            <tbody>
              {days
                .filter((d) => d.usd > 0)
                .reverse()
                .map((d) => (
                  <tr key={d.label}>
                    <td>{d.label}</td>
                    <td>{money(d.usd)}</td>
                  </tr>
                ))}
            </tbody>
          </table>
        ) : (
          <div className="chart" role="img" aria-label={`Spending per day for the last ${DAYS} days, ${money(total)} in total`}>
            <div className="chart-plot" style={{ height: HEIGHT }} onMouseLeave={() => setAt(null)}>
              <span className="chart-max">{money(max)}</span>
              {days.map((d, i) => (
                <div key={d.label} className="chart-day" onMouseEnter={() => setAt(i)}>
                  {d.usd > 0 && <div className="chart-bar" style={{ height: `max(3px, ${(d.usd / max) * 100}%)`, animationDelay: `${i * 12}ms` }} />}
                </div>
              ))}
              {on && (
                <div className="chart-tip" style={{ left: `clamp(48px, ${((at! + 0.5) / DAYS) * 100}%, calc(100% - 48px))` }}>
                  <strong>{on.usd > 0 ? money(on.usd) : 'Nothing spent'}</strong>
                  <span>{on.label}</span>
                </div>
              )}
            </div>
            <div className="chart-axis">
              <span>{days[0].label}</span>
              <span>{days[Math.floor(DAYS / 2)].label}</span>
              <span>Today</span>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
