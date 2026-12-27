import { useCallback, useEffect, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { api, errorText } from './api';
import { isActive, needsYou } from './format';
import type { Boot, Config, Inbox, Integration, Message, PiConfig, Routine, Run, Workspace } from './types';

/** App state. The Rust engine is the source of truth; this mirrors its events. */
export function useTota() {
  const [boot, setBoot] = useState<Boot | null>(null);
  const [fatal, setFatal] = useState<string | null>(null);
  const [config, showConfig] = useState<Config | null>(null);
  const latest = useRef<Config | null>(null);
  const saving = useRef<Promise<unknown>>(Promise.resolve());
  const setConfig = useCallback((c: Config) => {
    latest.current = c;
    showConfig(c);
  }, []);
  const [runs, setRuns] = useState<Run[]>([]);
  const [routines, setRoutines] = useState<Routine[]>([]);
  const [paused, setPausedState] = useState(false);
  const [spentToday, setSpentToday] = useState(0);
  const [secrets, setSecrets] = useState({ slack: false, linear: false });
  const [workspace, setWorkspace] = useState<Workspace | null>(null);
  const [pi, setPi] = useState<PiConfig | null>(null);
  const [inbox, setInbox] = useState<Inbox | null>(null);
  const [inboxLoading, setInboxLoading] = useState(false);
  const [integrations, setIntegrations] = useState<Integration[]>([]);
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

  const refreshInbox = useCallback(async () => {
    const path = wsPath.current;
    setInboxLoading(true);
    try {
      const next = await api.inbox(path);
      if (wsPath.current === path) setInbox(next);
    } finally {
      setInboxLoading(false);
    }
  }, []);

  const refreshPi = useCallback(async () => setPi(await api.piConfig()), []);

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
      listen<Routine[]>('tota:routines', ({ payload }) => setRoutines(payload)),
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
        wsPath.current = b.config.activeWorkspace;
        void refreshPi();
        void api.integrations().then((all) => alive && setIntegrations(all));
        await refreshWorkspace();
        void refreshInbox();
      })
      .catch((e) => alive && setFatal(errorText(e)));
    const onFocus = () => void refreshWorkspace();
    window.addEventListener('focus', onFocus);
    return () => {
      alive = false;
      window.removeEventListener('focus', onFocus);
      subs.forEach((s) => void s.then((off) => off()));
    };
  }, [refreshInbox, refreshPi, refreshWorkspace]);

  const waiting = runs.filter(needsYou).length;
  useEffect(() => {
    void getCurrentWindow()
      .setBadgeCount(waiting || undefined)
      .catch(() => {});
  }, [waiting]);

  // One save at a time, each from the newest settings, so two quick changes both stay.
  const updateConfig = useCallback(
    (change: Partial<Config> | ((c: Config) => Partial<Config>)) => {
      const save = saving.current.then(async () => {
        const before = latest.current;
        if (!before) return false;
        const next = { ...before, ...(typeof change === 'function' ? change(before) : change) };
        setConfig(next);
        try {
          setConfig(await api.saveConfig(next));
          return true;
        } catch (e) {
          setConfig(before);
          say(errorText(e), true);
          return false;
        }
      });
      saving.current = save;
      return save;
    },
    [say, setConfig],
  );

  const openWorkspace = useCallback(
    async (path: string) => {
      const w = await api.inspectWorkspace(path);
      if (!w.exists) {
        say(`Folder not found: ${path}`, true);
        return;
      }
      wsPath.current = w.path;
      setWorkspace(w);
      setInbox(null);
      await updateConfig((c) => ({
        activeWorkspace: w.path,
        recentWorkspaces: [w.path, ...c.recentWorkspaces.filter((p) => p !== w.path)].slice(0, 8),
      }));
      void refreshInbox();
    },
    [refreshInbox, say, updateConfig],
  );

  const setPaused = useCallback(
    (on: boolean) =>
      attempt(async () => {
        await api.setPaused(on);
        setPausedState(on);
      }),
    [attempt],
  );

  return {
    boot, fatal, config, runs, routines, paused, spentToday, secrets, workspace, pi, inbox, inboxLoading, integrations, toast,
    say, attempt, updateConfig, openWorkspace, setPaused, setSecrets, refreshWorkspace, refreshInbox, refreshPi,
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
