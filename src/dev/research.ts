/** What a research ends with, for the preview: a design, and the work in parts. */
import type { Message, Part, Run } from '../lib/types';

export const RESEARCH_PAGE = `<p class="lead">Use a link with a random token, kept in a table of its own. It can be switched off, which a signed link can't.</p>
<figure><pre class="mermaid">flowchart LR
  A["Cart page"] -->|"Share"| B["share()"]
  B --> C[("cart_links")]
  D["/shared/:token"] --> E{"Known and not expired?"}
  C --> E
  E -->|yes| F["A copy of the cart"]
  E -->|no| G["Says that the link ended"]</pre><figcaption>Whoever opens the link gets a copy, so nobody changes the cart of someone else.</figcaption></figure>
<h2>Two ways</h2>
<table><tr><th></th><th>Token in a table</th><th>Signed link</th></tr><tr><td>Can be switched off</td><td><span class="tag good">Yes</span></td><td><span class="tag bad">No</span></td></tr><tr><td>New table</td><td>One</td><td>None</td></tr><tr><td>Length of the link</td><td>32 characters</td><td>Grows with the cart</td></tr></table>
<p>The signed link is less work, but a link that was sent to the wrong person would stay open. <code>src/cart/save.ts</code> already keeps carts in the database, so the table fits in.</p>
<h2>Still open</h2><ul><li>How long a link works. The parts say 30 days.</li></ul>`;

const part = (n: number, title: string, flow: Part['flow'], needs: number[], text: string, ...doneWhen: string[]): Part => ({ id: `p${n}`, title, flow, needs: needs.map((x) => `p${x}`), text, doneWhen });
export const PARTS: Part[] = [
  part(1, 'Check the owner when a saved cart is opened', 'bug', [], '`load(id)` in `src/cart/save.ts` looks a cart up by its id alone, so anyone signed in can open it. Compare the owner with the session.', 'Opening the saved cart of another account gives a 404', 'Your own saved carts still open'),
  part(2, 'Keep links to shared carts', 'feature', [1], 'Add a table `cart_links` with `token`, `cart_id` and `expires_at`, and `share(cartId)` in `src/cart/share.ts`. The token is 32 random characters. A link works for **30 days**.', 'Sharing a cart gives a link with a token that can’t be guessed', 'Only the owner can share a cart'),
  part(3, 'Open a shared cart', 'feature', [2], 'Add the page `/shared/:token`. It shows a copy of the items with today’s prices and a button that puts them in your own cart.', 'A link shows the items to someone who is not signed in', 'A link that ended says so, and shows no items'),
  part(4, 'Add a Share button to the cart', 'quick', [2, 3], 'Put **Share** next to **Save** in `src/cart/page.tsx`. It copies the link and says so.', 'A click on Share copies a link that opens the same cart'),
  part(5, 'Delete links that ended', 'quick', [2], 'Remove rows of `cart_links` that expired in the job that clears old carts, `src/jobs/nightly.ts`.', 'After the job ran, no link that expired is left'),
  part(6, 'Say how long a link works', 'quick', [], 'Put the 30 days in the settings of the shop, in `src/settings.ts`.', 'Another number of days there changes when a new link ends'),
  part(7, 'Tell the owner before a link ends', 'feature', [6], 'Send a mail three days before a link ends, from `src/jobs/nightly.ts`.', 'The owner gets one mail for each link that is about to end'),
];

/** `?research` before anything started, `?research=started` with something of everything. */
export function researchFor(kind: string, run: (r: Partial<Run>) => Run, msg: (id: string, role: Message['role'], text: string, more?: Partial<Message>) => Message): { runs: Run[]; said: Message[] } {
  const now = Date.now();
  const started = kind === 'started';
  const task = (n: number, r: Partial<Run>) => run({ id: `share-${n}`, title: PARTS[n - 1].title, parent: 'share', part: { id: `p${n}`, needs: PARTS[n - 1].needs }, worktree: '/w', createdAt: now - 2e6 + n, ...r });
  const lined = (line: number, lineWhy: string): Partial<Run> => ({ status: 'queued', line, lineWhy, worktree: undefined, costUsd: 0, steps: 0 });
  return {
    runs: [
      run({ id: 'share', title: 'How should shoppers share a cart?', mode: 'ask', research: true, updatedAt: now - 3e5, parts: PARTS.map((p, i) => (started ? { ...p, run: i === 4 ? 'gone' : `share-${i + 1}` } : p)) }),
      ...(started ? [
        task(1, { outcome: 'pr', filesChanged: 2, additions: 21, deletions: 3, pr: { url: 'https://github.com/you/storefront/pull/219', number: 219, state: 'MERGED', isDraft: false, checks: 'pass', review: 'APPROVED' } }),
        task(2, { status: 'review', filesChanged: 4, additions: 96, deletions: 2 }),
        task(3, lined(1, 'Waits for your decision on “Keep links to shared carts”')),
        task(4, lined(2, 'Waits for your decision on “Keep links to shared carts”')),
        task(6, { status: 'error', seen: true }),
        task(7, lined(3, '“Say how long a link works” failed, so this does not start by itself')),
      ] : []),
    ],
    said: [
      msg('1', 'user', 'How should shoppers share a cart with someone else?'),
      ...['src/cart/save.ts', 'src/cart/page.tsx', 'src/jobs/nightly.ts'].map((f, i) => msg(`r${i}`, 'tool', f, { tool: 'read', ok: true, output: '…' })),
      msg('design', 'tool', 'Sharing a cart with a link', { tool: 'show_page', ok: true }),
      msg('parts', 'tool', PARTS.map((p) => p.title).join('\n'), { tool: 'submit_parts', ok: true }),
      msg('2', 'assistant', 'I recommend a link with a random token in a table of its own, because it can be switched off. Saved carts have a hole that comes first: anyone signed in can open them. You decide how long a link works.'),
    ],
  };
}
