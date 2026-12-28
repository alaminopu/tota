/** Saves changes one at a time, each made from the newest value, so two quick changes both stay. */
export function createSaver<T extends object>(o: {
  get: () => T | null;
  /** Called with the expected value at once, then with what was really saved, or with the old one after a failure. */
  set: (value: T) => void;
  /** `saved` is false when the value was changed elsewhere since. Then the change is made again, from that. */
  save: (value: T) => Promise<{ saved: boolean; value: T }>;
  failed: (error: unknown) => void;
}) {
  let last: Promise<unknown> = Promise.resolve();
  return (change: Partial<T> | ((now: T) => Partial<T>)): Promise<boolean> => {
    const mine = last.then(async () => {
      let before = o.get();
      if (!before) return false;
      try {
        for (;;) {
          const next: T = { ...before, ...(typeof change === 'function' ? change(before) : change) };
          o.set(next);
          const now = await o.save(next);
          o.set(now.value);
          if (now.saved) return true;
          before = now.value;
        }
      } catch (e) {
        o.set(before);
        o.failed(e);
        return false;
      }
    });
    last = mine;
    return mine;
  };
}
