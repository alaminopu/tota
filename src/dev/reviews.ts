/** Sample reviews of the sample pull request, for the preview and the website's demo. */
import type { Report } from '../lib/types';

/** The first look at the sample pull request. */
export const firstReview: Report = {
  verdict: 'changes',
  summary: 'Adds carts that signed-in shoppers can save and reopen later. The storage and the page are solid, but any signed-in user can open someone else’s cart.',
  walkthrough: [
    { title: 'A new table holds saved carts', text: 'Each row keeps the owner, the items as JSON and a name. There is an index on the owner, which the list page needs.', files: ['migrations/0042_saved_carts.sql'] },
    { title: 'Saving and loading', text: '`saveCart()` copies the open cart and `loadCart()` puts it back. **Prices are looked up again** when a cart is loaded, so an old cart never sells at an old price.', files: ['src/cart/save.ts', 'src/cart/price.ts'] },
    { title: 'The page', text: 'A list with rename and delete. Deleting asks first.', files: ['src/pages/saved-carts.tsx'] },
  ],
  tried: 'Installed it, ran the cart tests (**31 passed**) and saved a cart in the running app.\n\n- Signed in as a second shopper and opened `/saved-carts/1`: it showed the first shopper’s cart.\n- Removed a product that was in a saved cart: the page showed an error.',
  impact: [
    { text: 'Signed-in shoppers can keep up to 20 carts and open them on any device.', file: 'src/cart/save.ts', line: 16 },
    { text: 'Opening a saved cart replaces the one that is open now.', file: 'src/pages/saved-carts.tsx', line: 24 },
  ],
  breaking: [{ text: '`priceOf()` now throws for a product without a price. It gave 0 before, so other code that calls it can fail.', file: 'src/cart/price.ts', line: 18 }],
  gaps: [
    { text: 'No test opens a cart of someone else, or one with a product that is gone.', file: '' },
    { text: 'Nothing says what happens to saved carts when their product is renamed.', file: 'migrations/0042_saved_carts.sql', line: 5 },
  ],
  findings: [
    { severity: 'critical', title: 'Anyone signed in can open any saved cart', file: 'src/cart/save.ts', line: 42, detail: '`loadCart(id)` looks the cart up by id alone. Ids count up from 1, so trying the next number shows another shopper’s cart.', fix: 'Look it up by owner too:\n\n```ts\ndb.carts.find({ id, ownerId: user.id })\n```' },
    { severity: 'warning', title: 'A deleted product breaks the whole cart', file: 'src/cart/price.ts', line: 18, detail: '`priceOf()` throws when the product is gone, so the page shows an error instead of the other items.', fix: 'Skip the missing item and tell the shopper it is no longer sold.' },
    { severity: 'nit', title: 'The list is not sorted', file: 'src/pages/saved-carts.tsx', line: 31, detail: 'Carts come back in whatever order the database likes.', fix: 'Sort by when they were saved, newest first.' },
  ],
};
export const reviewText = `Adds carts that signed-in shoppers can save and reopen later. The storage and the page are solid, but any signed-in user can open someone else’s cart.

**Critical** \`src/cart/save.ts:42\` Anyone signed in can open any saved cart. Look it up by owner too.

**Warning** \`src/cart/price.ts:18\` A deleted product breaks the whole cart. Skip the missing item and tell the shopper.`;

const [owner, gone, order] = firstReview.findings;
const comment = { kind: 'comment' as const, severity: '' as const, fix: '' };

/** A later look at it: what became of the first one's findings and of the open comments, and then what is new. */
export const secondReview: Report = {
  verdict: 'changes',
  summary: 'Empty carts are refused now and old prices are gone. **Anyone signed in can still open any saved cart**, so this can’t go in yet.',
  walkthrough: firstReview.walkthrough,
  earlier: [
    { ...owner, id: 'f1', kind: 'finding', by: '', url: '', state: 'open', proof: '`loadCart()` still looks the cart up by id alone, and the route only checks that someone is signed in.' },
    { ...gone, id: 'f2', kind: 'finding', by: '', url: '', state: 'open', proof: '`priceOf()` still throws, and nothing in `loadCart()` catches it.' },
    { ...comment, id: 'c1', title: 'Can we ask before this throws away the cart I have open?', file: 'src/pages/saved-carts.tsx', line: 24, detail: 'noor: Can we ask before this throws away the cart I have open? I lost one while testing.\n\nmaya: Good point, will do.', by: 'noor', url: 'https://github.com/you/storefront/pull/209#discussion_r1', state: 'open', proof: '`open()` still replaces the cart without asking.' },
    { ...comment, id: 'c2', title: 'This saves empty carts too', file: 'src/cart/save.ts', line: 20, detail: 'lena: This saves empty carts too. The list fills up with nothing.', by: 'lena', url: 'https://github.com/you/storefront/pull/209#discussion_r2', state: 'fixed', proof: '`saveCart()` throws when the cart has no items.' },
    { ...order, id: 'f3', kind: 'finding', by: '', url: '', line: null, state: 'gone', proof: 'The design now asks for the order the shopper saved them in, which is what the list shows.' },
    { ...comment, id: 'c3', title: 'Should this also move the old wishlists?', file: 'migrations/0042_saved_carts.sql', line: 1, detail: 'raj: Should this also move the old wishlists?', by: 'raj', url: 'https://github.com/you/storefront/pull/209#discussion_r3', state: 'gone', proof: 'There is no wishlist table in this repository any more.' },
  ],
  findings: [
    { severity: 'warning', title: 'Two saves at once can go over the limit', file: 'src/cart/save.ts', line: 23, detail: '`saveCart()` counts first and inserts after. Two requests at the same time both see 19 carts, and both save.', fix: 'Count and insert in one transaction, or let the database check the limit.' },
  ],
  impact: firstReview.impact,
  breaking: [],
  gaps: [{ text: 'Still no test that opens a cart of someone else.', file: '' }],
};
export const secondText = `Empty carts are refused now and old prices are gone. **Anyone signed in can still open any saved cart**, so this can’t go in yet.

### Still open

- **Anyone signed in can open any saved cart** (\`src/cart/save.ts:42\`): loadCart() still looks the cart up by id alone.

- [Comment by noor](https://github.com/you/storefront/pull/209#discussion_r1) (\`src/pages/saved-carts.tsx:24\`): open() still replaces the cart without asking.

### Warnings

- **Two saves at once can go over the limit** (\`src/cart/save.ts:23\`)`;
