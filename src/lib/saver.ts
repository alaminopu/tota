/** Saves changes one at a time, each made from the newest value, so two quick changes both stay. */
export function createSaver<T extends object>(o: {
  get: () => T | null;
  /** Called with the expected value at once, then with what was really saved, or with the old one after a failure. */
  set: (value: T) => void;
  save: (value: T) => Promise<T>;
  failed: (error: unknown) => void;
}) {
  let last: Promise<unknown> = Promise.resolve();
  return (change: Partial<T> | ((now: T) => Partial<T>)): Promise<boolean> => {
    const mine = last.then(async () => {
      const before = o.get();
      if (!before) return false;
      try {
        const next = { ...before, ...(typeof change === 'function' ? change(before) : change) };
        o.set(next);
        o.set(await o.save(next));
        return true;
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
