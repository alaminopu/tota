import React, { useEffect, useState } from 'react';
import { Coins, FileCheck2, Gavel, GitMerge, GitPullRequest, ListChecks, type LucideIcon } from 'lucide-react';
import type { Activity } from '../lib/types';
import type { Tota } from '../lib/useTota';
import { api } from '../lib/api';
import { ACTIONS, money } from '../lib/format';
import { ActionIcon, Head, type Tone } from './marks';
import { Tile } from './ui';
import SpendChart from './SpendChart';
import TaskList from './TaskList';

const Stat = ({ icon, tone, name, value }: { icon: LucideIcon; tone: Tone; name: string; value: number | string }) => (
  <div className="stat">
    <Tile icon={icon} tone={tone} />
    <span>
      <strong>{value}</strong>
      <span className="dim">{name}</span>
    </span>
  </div>
);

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

  return (
    <section>
      <header className="page-head">
        <div>
          <h1>Activity</h1>
          <p>Last 30 days</p>
        </div>
        <input className="field search" type="search" placeholder="Search tasks" aria-label="Search tasks" value={q} onChange={(e) => setQ(e.target.value)} />
      </header>
      {!q && (
        <div className="stats">
          <Stat icon={ListChecks} tone="blue" name="Tasks" value={recent.length} />
          <Stat icon={GitPullRequest} tone="sage" name="Pull requests" value={prs.length} />
          <Stat icon={GitMerge} tone="violet" name="Merged" value={merged} />
          <Stat icon={FileCheck2} tone="amber" name="Applied" value={kept} />
          <Stat icon={Coins} tone="coral" name="Spent" value={money(spent)} />
        </div>
      )}
      {data && !q && <SpendChart spend={data.spend} />}
      <div className="group">
        <Head icon={ListChecks} tone="blue">All tasks</Head>
        <TaskList tota={tota} runs={runs} query={q} onOpen={onOpen} showRepo />
      </div>
      {!!data?.audit.length && !q && (
        <div className="group">
          <Head icon={Gavel} tone="violet">Decisions and outside actions</Head>
          {data.audit.slice(0, 60).map((a, i) => (
            <div className="audit" key={i}>
              <span className="dim">{new Date(a.at).toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' })}</span>
              <span className="audit-what"><ActionIcon action={a.action} />{ACTIONS[a.action] ?? a.action}</span>
              <span className="audit-detail">{a.detail}</span>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
