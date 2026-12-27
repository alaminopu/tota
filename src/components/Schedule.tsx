import React, { useEffect, useState } from 'react';
import { CalendarDays, MapPin, Plus, Video } from 'lucide-react';
import type { CalEvent } from '../lib/types';
import { aroundNow, clock, span } from '../lib/desk';
import { Head } from './marks';
import { openLink } from './ui';

/** Re-renders every half minute, for anything that shows the time. */
export function useNow() {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(t);
  }, []);
  return now;
}

/** One day's calendar. Today it follows the clock: what is over fades, what is on stands out. */
export default function Schedule({
  events,
  error,
  live,
  connected,
  onConnect,
}: {
  events: CalEvent[] | null;
  error?: string | null;
  live: boolean;
  connected: boolean;
  onConnect: () => void;
}) {
  const now = useNow();
  const { current, next } = aroundNow(events ?? [], now);
  const allDay = (events ?? []).filter((e) => e.allDay);
  const timed = (events ?? []).filter((e) => !e.allDay);
  const free = live && !current && next ? `Free for ${span(next.start - now)}` : live && !current && !next && timed.length > 0 ? 'Free for the rest of the day' : '';
  return (
    <aside className="schedule" aria-label="Calendar">
      <Head icon={CalendarDays} tone="coral">Calendar</Head>
      {!connected ? (
        <div className="schedule-empty">
          <CalendarDays size={18} />
          <p>See your meetings next to your work.</p>
          <button className="btn small" onClick={onConnect}>
            <Plus size={12} />
            Connect
          </button>
        </div>
      ) : (
        <>
          {!events && <p className="schedule-none schedule-wait">Loading…</p>}
          {allDay.map((e) => (
            <div key={e.id} className="all-day" title={e.title}>{e.title}</div>
          ))}
          {events && timed.length === 0 && !error && <p className="schedule-none">{live ? 'No meetings today' : 'No meetings'}</p>}
          <ol>
            {timed.map((e) => {
              const on = live && e === current;
              return (
                <React.Fragment key={e.id}>
                  {free && e === next && <li className="now-line">{free}</li>}
                  <li className={`event ${on ? 'on' : live && e.end <= now ? 'over' : ''}`}>
                    <span className="event-time">{clock(e.start)}</span>
                    <span className="event-main">
                      <span className="event-title">{e.title}</span>
                      <span className="event-sub">
                        {on ? `${span(e.end - now)} left` : span(e.end - e.start)}
                        {e.location && !/^https?:/.test(e.location) && (
                          <>
                            <MapPin size={10} />
                            {e.location}
                          </>
                        )}
                      </span>
                      {e.join && (!live || e.end > now) && (on || (live && e === next)) && (
                        <button className={`btn small ${on ? 'primary' : ''}`} onClick={() => openLink(e.join)}>
                          <Video size={12} />
                          Join
                        </button>
                      )}
                    </span>
                  </li>
                </React.Fragment>
              );
            })}
            {free && !next && <li className="now-line">{free}</li>}
          </ol>
          {error && <p className="schedule-none minus">{error}</p>}
        </>
      )}
    </aside>
  );
}
