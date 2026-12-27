/** Sample pull requests for the preview and the website's demo. */
import type { FileChange, PrView } from '../lib/types';

const save = `import { db } from '../db';
import type { User } from '../auth/user';
import { priceOf } from './price';
import type { Cart, Item } from './types';

/** A cart someone kept for later. */
export interface SavedCart {
  id: number;
  ownerId: string;
  name: string;
  items: { sku: string; qty: number }[];
  savedAt: Date;
}

// Enough for anyone, and it keeps the page short.
const MAX_SAVED = 20;

/** Copies the open cart, so it can be picked up later. */
export async function saveCart(user: User, cart: Cart, name: string) {
  if (cart.items.length === 0) {
    throw new Error('An empty cart cannot be saved.');
  }
  const count = await db.carts.count({ ownerId: user.id });
  if (count >= MAX_SAVED) {
    throw new Error(\`You can save up to \${MAX_SAVED} carts.\`);
  }
  return db.carts.insert({
    ownerId: user.id,
    name: name.trim() || 'My cart',
    items: cart.items.map(({ sku, qty }) => ({ sku, qty })),
    savedAt: new Date(),
  });
}

export async function listCarts(user: User): Promise<SavedCart[]> {
  return db.carts.findAll({ ownerId: user.id });
}

/** Puts a saved cart back. Prices are looked up again, so an old cart never sells at an old price. */
export async function loadCart(id: number): Promise<Cart> {
  // Signed-in users only: the route checks the session.
  const saved = await db.carts.find({ id });
  if (!saved) throw new Error('That cart no longer exists.');
  const items: Item[] = [];
  for (const { sku, qty } of saved.items) {
    items.push({ sku, qty, price: await priceOf(sku) });
  }
  return { items };
}
`;

const price = `import { db } from '../db';
import { cached } from '../cache';

const FRESH_FOR = 60;

export interface Price {
  sku: string;
  cents: number;
  currency: string;
}

const find = cached(FRESH_FOR, (sku: string) => db.prices.find({ sku }));

/** What a product costs now. */
export async function priceOf(sku: string): Promise<number> {
  const price = await find(sku);
  // Saved carts can be older than the product they hold.
  if (!price) throw new Error(\`No price for \${sku}.\`);
  return price.cents;
}

export function format(cents: number, currency = 'EUR') {
  return new Intl.NumberFormat('en', { style: 'currency', currency }).format(cents / 100);
}

/** Rounds the way the payment provider does: half a cent goes up. */
export function round(cents: number) {
  return Math.floor(cents + 0.5);
}
`;

const page = `import { useState } from 'react';
import { listCarts, loadCart, type SavedCart } from '../cart/save';
import { useCart } from '../cart/context';
import { useLoader } from '../hooks/loader';
import { Button, Confirm, Page } from '../ui';

export default function SavedCarts() {
  const { data: carts, reload } = useLoader(listCarts);
  const { replace } = useCart();
  const [removing, setRemoving] = useState<SavedCart | null>(null);

  if (!carts) return <Page title="Saved carts" loading />;
  if (carts.length === 0) {
    return (
      <Page title="Saved carts">
        <p>Save a cart to find it here later.</p>
      </Page>
    );
  }

  const open = async (id: number) => {
    // Replaces what is in the cart now.
    // Nothing is lost: that one can be saved first.
    replace(await loadCart(id));
  };

  return (
    <Page title="Saved carts">
      <ul className="cart-list">
        {/* Rename and delete are on each row. */}
        {carts.map((c) => (
          <li key={c.id}>
            <strong>{c.name}</strong>
            <Button onClick={() => open(c.id)}>Open</Button>
            <Button kind="quiet" onClick={() => setRemoving(c)}>Delete</Button>
          </li>
        ))}
      </ul>
      {removing && <Confirm title={\`Delete \${removing.name}?\`} onClose={() => setRemoving(null)} onYes={reload} />}
    </Page>
  );
}
`;

const table = `CREATE TABLE saved_carts (
  id        SERIAL PRIMARY KEY,
  owner_id  TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
  name      TEXT NOT NULL,
  items     JSONB NOT NULL,
  saved_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX saved_carts_owner ON saved_carts (owner_id);
`;

const lock = `{
  "name": "storefront",
  "dependencies": {
    "react": "19.2.0",
    "sharp": "0.35.1",
    "zod": "4.1.0"
  }
}
`;

const texts: Record<string, string> = { 'migrations/0042_saved_carts.sql': table, 'src/cart/price.ts': price, 'src/cart/save.ts': save, 'src/pages/saved-carts.tsx': page, 'package.json': lock };
const linesOf = (text: string) => text.replace(/\n$/, '').split('\n');
const added = (path: string) => {
  const l = linesOf(texts[path]);
  return { file: { path, status: 'A', additions: l.length, deletions: 0 } as FileChange, diff: `diff --git a/${path} b/${path}\n@@ -0,0 +1,${l.length} @@\n${l.map((x) => `+${x}`).join('\n')}\n` };
};
const changed = (path: string, additions: number, deletions: number, patch: string) => ({ file: { path, status: 'M', additions, deletions } as FileChange, diff: `diff --git a/${path} b/${path}\n${patch}\n` });

const carts = [
  added('migrations/0042_saved_carts.sql'),
  changed('src/cart/price.ts', 2, 1, `@@ -14,7 +14,8 @@ const find = cached(FRESH_FOR, (sku: string) => db.prices.find({ sku }));
 /** What a product costs now. */
 export async function priceOf(sku: string): Promise<number> {
   const price = await find(sku);
-  if (!price) return 0;
+  // Saved carts can be older than the product they hold.
+  if (!price) throw new Error(\`No price for \${sku}.\`);
   return price.cents;
 }
 `),
  added('src/cart/save.ts'),
  added('src/pages/saved-carts.tsx'),
];
const sharp = [changed('package.json', 1, 1, `@@ -2,6 +2,6 @@
   "name": "storefront",
   "dependencies": {
     "react": "19.2.0",
-    "sharp": "0.34.4",
+    "sharp": "0.35.1",
     "zod": "4.1.0"
   }`)];

export const HEAD = 'c4f1'.repeat(10);

export function prView(url: string, title: string, author: string): PrView {
  const number = Number(url.split('/').pop());
  const parts = number === 209 ? carts : sharp;
  return {
    url, number, title, author, state: 'OPEN', isDraft: false, base: 'main', branch: number === 209 ? 'saved-carts' : 'change', head: HEAD,
    body: number === 209 ? 'Shoppers asked to keep a cart for later. This adds **saved carts**: up to 20 for each person, on their own page.\n\n- Saving copies the open cart\n- Opening one looks up today’s prices' : '',
    files: parts.map((p) => p.file), diff: parts.map((p) => p.diff).join(''),
  };
}

export function prFile(path: string): string {
  if (!(path in texts)) throw new Error('GitHub could not find it. It may be deleted, or your account can’t see it.');
  return texts[path];
}
