import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { agentReady } from './agent';
import { api, errorText } from './api';
import { newest } from './connect';
import { withProject } from './projects';
import { setTheme, theme } from './theme';
import { createSaver } from './saver';
import { baseName, isActive } from './format';
import type { HowTo, Shared, Boot, Config, Day, Desk, Inbox, Integration, Message, PiConfig, Routine, Run, Workspace } from './types';

/**
 * App state. The Rust engine is the source of truth; this mirrors its events. The small window for a new task only reads:
 * what it opens there stays out of the settings, which belong to the large one.
 */
export function useTota({ small = false } = {}) {
  const [boot, setBoot] = useState<Boot | null>(null);
  const [fatal, setFatal] = useState<string | null>(null);
  const [config, showConfig] = useState<Config | null>(null);
  const latest = useRef<Config | null>(null);
  const setConfig = useCallback((c: Config) => {
    // A slow answer never brings back an older state.
    if ((c.rev ?? 0) < (latest.current?.rev ?? 0)) return;
    latest.current = c;
    showConfig(c);
  }, []);
  const [runs, setRuns] = useState<Run[]>([]);
  const [routines, setRoutines] = useState<Routine[]>([]);
  const [paused, setPausedState] = useState(false);
  const [spentToday, setSpentToday] = useState(0);
  const [howto, setHowto] = useState<Record<string, HowTo>>({});
  const [shared, setShared] = useState<Record<string, Shared>>({});
  const [secrets, setSecrets] = useState({ slack: false, slackAs: '', linear: false, jira: false, gitlab: false, gitlabHost: '', sentry: false, calendar: false });
  const [workspace, setWorkspace] = useState<Workspace | null>(null);
  const [pi, setPi] = useState<PiConfig | null>(null);
  const [inbox, setInbox] = useState<Inbox | null>(null);
  const [inboxLoading, setInboxLoading] = useState(false);
  const [integrations, setIntegrations] = useState<Integration[]>([]);
  const [desk, setDesk] = useState<Desk | null>(null);
  const [toast, setToast] = useState<{ text: string; bad: boolean } | null>(null);
  const toastTimer = useRef(0);
  const wsPath = useRef('');

  const say = useCallback((text: string, bad = false) => {
    setToast({ text, bad });
    window.clearTimeout(toastTimer.current);
    toastTimer.current = window.setTimeout(() => setToast(null), bad ? 9000 : 3000);
  }, []);

  /** Run an action; show its error instead of throwing. Resolves to success. */
  const attempt = useCallback(
    async (fn: () => Promise<unknown>, done?: string) => {
      try {
        await fn();
        if (done) say(done);
        return true;
      } catch (e) {
        say(errorText(e), true);
        return false;
      }
    },
    [say],
  );

  const refreshWorkspace = useCallback(async () => {
    if (!wsPath.current) return;
    const path = wsPath.current;
    const w = await api.inspectWorkspace(path);
    if (wsPath.current === path) setWorkspace(w);
  }, []);

  const askInbox = useRef(newest()).current;
  const refreshInbox = useCallback(async () => {
    const path = wsPath.current;
    const current = askInbox();
    setInboxLoading(true);
    try {
      const next = await api.inbox(path);
      if (current() && wsPath.current === path) setInbox(next);
    } finally {
      if (current()) setInboxLoading(false);
    }
  }, []);

  const piNow = useRef<PiConfig | null>(null);
  const refreshPi = useCallback(async () => {
    const now = await api.piConfig();
    piNow.current = now;
    // The same answer is no reason to reset what someone is choosing in Settings.
    setPi((old) => (JSON.stringify(old) === JSON.stringify(now) ? old : now));
  }, []);

  useEffect(() => {
    let alive = true;
    const subs = [
      listen<Run>('tota:run', ({ payload }) => {
        setRuns((all) => {
          const i = all.findIndex((r) => r.id === payload.id);
          if (i < 0) return [payload, ...all];
          const next = [...all];
          next[i] = payload;
          return next;
        });
        if (!isActive(payload.status)) {
          void refreshWorkspace();
          void api.activity().then((a) => alive && setSpentToday(a.spentToday));
        }
      }),
      listen<{ id: string }>('tota:run-deleted', ({ payload }) =>
        setRuns((all) => all.filter((r) => r.id !== payload.id)),
      ),
      // The agent changed a setting, because the user asked it to.
      listen<Config>('tota:config', ({ payload }) => {
        const was = latest.current?.recentWorkspaces ?? [];
        setConfig(payload);
        // The open project was taken off the list, or the first one was added.
        const gone = was.includes(wsPath.current) && !payload.recentWorkspaces.includes(wsPath.current);
        if (gone || (!wsPath.current && payload.activeWorkspace)) {
          wsPath.current = payload.activeWorkspace;
          setInbox(null);
          if (!wsPath.current) setWorkspace(null);
          void refreshWorkspace();
          if (!small && wsPath.current) void refreshInbox();
        }
      }),
      listen<boolean>('tota:paused', ({ payload }) => setPausedState(payload)),
      listen<Routine[]>('tota:routines', ({ payload }) => setRoutines(payload)),
      listen<Desk>('tota:desk', ({ payload }) => setDesk(payload)),
      listen<Record<string, HowTo>>('tota:howto', ({ payload }) => setHowto(payload)),
      listen<Record<string, Shared>>('tota:shared', ({ payload }) => setShared(payload)),
      listen<Integration[]>('tota:integrations', ({ payload }) => setIntegrations(payload)),
    ];
    // Subscribe first so nothing is missed between loading and listening.
    void Promise.all(subs)
      .then(() => api.boot())
      .then(async (b) => {
        if (!alive) return;
        setBoot(b);
        setConfig(b.config);
        setRuns(b.runs);
        setRoutines(b.routines);
        setPausedState(b.paused);
        setSpentToday(b.spentToday);
        setSecrets(b.secrets);
        setHowto(b.howto);
        setShared(b.shared);
        wsPath.current = b.config.activeWorkspace;
        void refreshPi();
        if (small) return refreshWorkspace();
        void api.desk().then((d) => alive && setDesk((now) => now ?? d));
        void api.integrations().then((all) => alive && setIntegrations(all));
        await refreshWorkspace();
        void refreshInbox();
      })
      .catch((e) => alive && setFatal(errorText(e)));
    // Someone who left to sign in or install in a terminal finds it done when they come back.
    const onFocus = () => {
      // It stays around while it is hidden, and the settings may have changed since.
      if (small)
        void api.boot().then((b) => {
          if (!alive) return;
          setConfig(b.config);
          // Projects can be gone. Else it keeps the one that was picked here.
          if (!b.config.recentWorkspaces.includes(wsPath.current)) wsPath.current = b.config.activeWorkspace;
          void refreshWorkspace();
        });
      void refreshWorkspace();
      if (piNow.current && (!agentReady(piNow.current, latest.current) || !piNow.current.claudeCode.signedIn)) void refreshPi();
    };
    window.addEventListener('focus', onFocus);
    return () => {
      alive = false;
      window.removeEventListener('focus', onFocus);
      subs.forEach((s) => void s.then((off) => off()));
    };
  }, [refreshInbox, refreshPi, refreshWorkspace, setConfig, small]);

  const updateConfig = useMemo(
    () => createSaver<Config>({ get: () => latest.current, set: setConfig, save: api.saveConfig, failed: (e) => say(errorText(e), true) }),
    [say, setConfig],
  );

  const chosen = config?.theme;
  // An older version kept the look in the window only. Moved over once: if that can't be saved, the next start tries again.
  const moved = useRef(false);
  useEffect(() => {
    if (chosen) {
      if (chosen !== theme()) setTheme(chosen);
    } else if (!small && chosen !== undefined && theme() !== 'system' && !moved.current) {
      moved.current = true;
      void updateConfig({ theme: theme() });
    }
  }, [chosen, small, updateConfig]);

  const opening = useRef(0);
  const openWorkspace = useCallback(
    /** The path that is open now, which is the whole repository's. Null when the folder is gone, undefined when another was picked meanwhile. */
    async (path: string): Promise<string | null | undefined> => {
      const turn = ++opening.current;
      const w = await api.inspectWorkspace(path);
      // Another project was picked in the meantime.
      if (turn !== opening.current) return undefined;
      if (!w.exists) {
        return null;
      }
      wsPath.current = w.path;
      setWorkspace(w);
      if (small) return w.path;
      setInbox(null);
      await updateConfig((c) => ({
        activeWorkspace: w.path,
        recentWorkspaces: withProject(c.recentWorkspaces, path, w.path),
        ...(!c.recentWorkspaces.includes(w.path) && c.setUpProjects && { workspaces: { ...c.workspaces, [w.path]: { ...(c.workspaces[w.path] ?? { setupCommand: '' }), setUpDue: true } } }),
      }));
      // Still the open project, even if a pick after it led nowhere.
      if (wsPath.current === w.path) void refreshInbox();
      if (turn !== opening.current) return undefined;
      if (path.startsWith(`${w.path}/`) || path.startsWith(`${w.path}\\`)) say(`${baseName(path)} is part of the ${w.name} repository, so ${w.name} is open`);
      return w.path;
    },
    [refreshInbox, say, small, updateConfig],
  );

  /**
   * Takes a project off the list, with everything that would start work in it. Nothing on disk changes. Its teams and
   * channels wait for you to choose another project, instead of quietly moving to one.
   */
  const removeProject = useCallback(
    (path: string) =>
      attempt(async () => {
        await Promise.all(routines.filter((r) => r.enabled && r.workspace === path).map((r) => api.saveRoutine({ ...r, enabled: false })));
        const left = latest.current!.recentWorkspaces.filter((p) => p !== path);
        const current = wsPath.current === path;
        if (current) {
          opening.current++;
          wsPath.current = '';
          setWorkspace(null);
          setInbox(null);
        }
        const saved = await updateConfig((c) => ({
          recentWorkspaces: c.recentWorkspaces.filter((p) => p !== path),
          activeWorkspace: current ? '' : c.activeWorkspace,
          desk: { ...c.desk, projects: Object.fromEntries(Object.entries(c.desk.projects).map(([k, p]) => [k, p === path ? '' : p])) },
        }));
        if (saved && current && left[0]) await openWorkspace(left[0]);
      }),
    [attempt, openWorkspace, routines, updateConfig],
  );

  // A project that was just added is set up as soon as there is an agent to do it.
  const settingUp = useRef(new Set<string>()).current;
  const canWork = agentReady(pi, config) && !paused;
  useEffect(() => {
    if (small || !config?.setUpProjects || !canWork) return;
    for (const path of config.recentWorkspaces.filter((p) => config.workspaces[p]?.setUpDue && !settingUp.has(p))) {
      settingUp.add(path);
      void attempt(async () => {
        // Noted first, so that it is never paid for twice.
        const noted = await updateConfig((c) => ({ workspaces: { ...c.workspaces, [path]: { ...c.workspaces[path], setUpDue: false } } }));
        if (noted && (await api.setUpProject(path, true))) say(`Setting up ${baseName(path)}, so that tasks can start right away`);
      }).finally(() => settingUp.delete(path));
    }
  }, [attempt, canWork, config, say, settingUp, small, updateConfig]);

  const setPaused = useCallback(
    (on: boolean) =>
      attempt(async () => {
        await api.setPaused(on);
        setPausedState(on);
      }),
    [attempt],
  );

  return {
    boot, fatal, config, runs, routines, paused, spentToday, secrets, howto, shared, workspace, pi, inbox, inboxLoading, integrations, desk, toast,
    say, attempt, latest: () => latest.current, updateConfig, openWorkspace, removeProject, setPaused, setSecrets, refreshWorkspace, refreshInbox, refreshPi,
  };
}
export type Tota = ReturnType<typeof useTota>;

/** The open run's transcript, kept live. */
export function useMessages(id: string | null): Message[] | null {
  const [messages, setMessages] = useState<Message[] | null>(null);
  useEffect(() => {
    setMessages(null);
    if (!id) return;
    let alive = true;
    let early: Message[] | null = [];
    const upsert = (all: Message[], m: Message) => {
      const i = all.findIndex((x) => x.id === m.id);
      if (i < 0) return [...all, m];
      const next = [...all];
      next[i] = m;
      return next;
    };
    const sub = listen<{ runId: string; message: Message }>('tota:message', ({ payload }) => {
      if (payload.runId !== id || !alive) return;
      if (early) early.push(payload.message);
      else setMessages((all) => upsert(all ?? [], payload.message));
    });
    void sub
      .then(() => api.getRun(id))
      .then((r) => {
        if (!alive) return;
        const held = early ?? [];
        early = null;
        setMessages(held.reduce(upsert, r.messages));
      })
      .catch(() => alive && setMessages([]));
    return () => {
      alive = false;
      void sub.then((off) => off());
    };
  }, [id]);
  return messages;
}

/** One day's calendar and work, read again every few minutes and when the window comes back. */
export function useDay(date: string, calendar: boolean): { day: Day | null } {
  const [day, setDay] = useState<Day | null>(null);
  useEffect(() => {
    let alive = true;
    const load = () => void api.day(date).then((d) => alive && setDay(d)).catch(() => {});
    load();
    const t = window.setInterval(load, 5 * 60_000);
    window.addEventListener('focus', load);
    return () => {
      alive = false;
      window.clearInterval(t);
      window.removeEventListener('focus', load);
    };
  }, [date, calendar]);
  // Never the day before's while the next one loads.
  return { day: day?.date === date ? day : null };
}

/** Marks failed tasks as seen once they are on screen in the focused window. */
export function useSeen(ids: string[]) {
  const key = ids.join(' ');
  useEffect(() => {
    if (!key) return;
    const mark = () => document.hasFocus() && void api.markSeen(key.split(' ')).catch(() => {});
    mark();
    window.addEventListener('focus', mark);
    return () => window.removeEventListener('focus', mark);
  }, [key]);
}
