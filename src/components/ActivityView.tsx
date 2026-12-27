import React, { useEffect, useState } from 'react';
import type { Activity } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { money, plural } from '../lib/format';
import SpendChart from './SpendChart';
import { RunRow } from './Today';
import { Empty } from './ui';

const ACTIONS: Record<string, string> = {
  plan: 'Plan', command: 'Command', sensitive_path: 'Sensitive file', step_limit: 'Step limit', question: 'Question',
  prompt: 'Prompt', apply: 'Applied', push: 'Pushed', open_pr: 'Opened PR', update_pr: 'Updated PR', post_review: 'Posted review',
  report_back: 'Posted link', slack_reply: 'Slack reply', discard: 'Discarded', pause_all: 'Paused all', resume_all: 'Resumed',
};

export default function ActivityView({ tota, onOpen }: { tota: Tota; onOpen: (id: string) => void }) {
  const [data, setData] = useState<Activity | null>(null);
  const [q, setQ] = useState('');
  const { runs } = tota;
  useEffect(() => {
    void api.activity().then(setData);
  }, [runs]);

  // Today and the 29 days before it, the same days the chart shows.
  const first = new Date();
  first.setHours(0, 0, 0, 0);
  first.setDate(first.getDate() - 29);
  const since = first.getTime();
  const cutoff = new Date(since).toLocaleDateString('sv');
  const spent = Object.entries(data?.spend ?? {}).reduce((n, [day, usd]) => (day >= cutoff ? n + usd : n), 0);
  const recent = runs.filter((r) => r.createdAt >= since);
  const prs = recent.filter((r) => r.pr);
  const merged = prs.filter((r) => r.pr!.state === 'MERGED').length;
  const kept = recent.filter((r) => r.outcome === 'applied').length;
  const found = runs.filter((r) => r.title.toLowerCase().includes(q.trim().toLowerCase()));

  return (
    <section>
      <header className="page-head">
        <div>
          <h1>Activity</h1>
          <p>
            Last 30 days: {plural(recent.length, 'task')}, {plural(prs.length, 'pull request')} ({merged} merged), {kept} applied,{' '}
            {money(spent)} spent
          </p>
        </div>
        <input className="field search" type="search" placeholder="Search tasks" aria-label="Search tasks" value={q} onChange={(e) => setQ(e.target.value)} />
      </header>
      {data && !q && <SpendChart spend={data.spend} />}
      <div className="group">
        <h2>All tasks</h2>
        {found.length === 0 && <Empty title={runs.length ? 'No tasks match' : 'No tasks yet'} />}
        {found.slice(0, 200).map((r) => (
          <RunRow key={r.id} run={r} onOpen={onOpen} showRepo />
        ))}
      </div>
      {!!data?.audit.length && !q && (
        <div className="group">
          <h2>Decisions and outside actions</h2>
          {data.audit.slice(0, 60).map((a, i) => (
            <div className="audit" key={i}>
              <span className="dim">{new Date(a.at).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' })}</span>
              <span>{ACTIONS[a.action] ?? a.action}</span>
              <span className="audit-detail">{a.detail}</span>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
