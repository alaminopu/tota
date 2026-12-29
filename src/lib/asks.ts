/** What an approval says in words. The exact call is always shown with it, as the words are only a reading of it. */
const words = (s: string) => s.replace(/([a-z\d])([A-Z])/g, '$1 $2').split(/[\s_.:-]+/).filter(Boolean).map((w) => w.toLowerCase());
const cap = (s: string) => (s ? s[0].toUpperCase() + s.slice(1) : s);
const ID = /^(id|key|identifier|number|slug)$/i;
const STATE = /^(status|state|stateId|resolution)$/;
const plain = (v: unknown): v is string | number | boolean => ['string', 'number', 'boolean'].includes(typeof v);

/** For example "Mark API-41 as resolved in Sentry?" */
export function askFor(server: string, tool: string, args: unknown): string {
  const all = args && typeof args === 'object' && !Array.isArray(args) ? Object.entries(args as Record<string, unknown>) : [];
  const short = (v: unknown) => plain(v) && String(v).length <= 40 && !String(v).includes('\n');
  // What is changed, not what it is changed to: its own name comes first, then the one the tool is about.
  const about = new RegExp(`^(${words(tool).join('|') || '-'})(_?(id|key|number|identifier))$`, 'i');
  const id = all.find(([k, v]) => ID.test(k) && short(v)) ?? all.find(([k, v]) => about.test(k) && short(v));
  const state = all.find(([k, v]) => STATE.test(k) && k !== 'stateId' && short(v));
  // Only when that is all it does. Anything more must not be left out of the title.
  if (id && state && all.length === 2 && /^(update|edit|set|change)/i.test(tool)) return `Mark ${id[1]} as ${words(String(state[1])).join(' ')} in ${server}?`;
  const name = cap(words(tool).join(' ')) || 'Use a tool';
  return `${name}${id ? ` ${id[1]}` : ''} in ${server}?`;
}

/** The arguments as a list of names and values, all of them. */
export function argRows(args: unknown): { name: string; value: string; code: boolean }[] {
  if (args === null || args === undefined) return [];
  if (typeof args !== 'object' || Array.isArray(args)) return [{ name: 'Input', value: JSON.stringify(args, null, 2), code: true }];
  return Object.entries(args).map(([k, v]) => ({ name: cap(words(k).join(' ')) || k, value: plain(v) ? String(v) : JSON.stringify(v, null, 2), code: !plain(v) }));
}
