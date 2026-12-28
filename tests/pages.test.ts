import { expect, test } from 'bun:test';
import mermaid from 'mermaid';
import { LOCKS } from '../src/components/Page';
import { asPicture, look } from '../src/lib/diagram';
import { pagesOf, wrap } from '../src/lib/page';
import type { Message } from '../src/lib/types';

const colors = (name: string) => (name === '--sans' ? 'Arial' : '#123456');
const draw = (text: string) => mermaid.render(undefined, text, { config: look(colors, false) });

test('a page runs nothing and reaches nothing', () => {
  expect(LOCKS).not.toContain('allow-scripts');
  expect(LOCKS).not.toMatch(/popups|forms|top-navigation/);
  const page = wrap('<p>Hi</p>', '--ink:#000', false);
  expect(page).toContain("default-src 'none'; img-src data:");
  // The policy counts only for what comes after it.
  expect(page.indexOf('Content-Security-Policy')).toBeLessThan(page.indexOf('<style>'));
});

test('the diagrams an agent is told to use can be drawn', async () => {
  for (const text of [
    'flowchart LR\n  A["Cart page"] -->|"Save (all)"| B{"Signed in?"}\n  subgraph g["Database"]\n    C[("carts")]\n  end\n  B -->|yes| C',
    'sequenceDiagram\n  actor U as Shopper\n  participant S as save.ts\n  U->>S: load(1)<br/>again\n  Note over S: No check\n  S-->>U: cart',
    'stateDiagram-v2\n  [*] --> Open\n  Open --> Saved: save',
    'erDiagram\n  USER ||--o{ CART : saves\n  CART {\n    int id\n    json items\n  }',
    'classDiagram\n  class Cart {\n    +save()\n  }\n  Cart --> Item',
  ]) {
    const { svg, width, height } = await draw(text);
    const picture = decodeURIComponent(asPicture(svg, width, height));
    expect(picture).toMatch(new RegExp(`^data:image/svg\\+xml;charset=utf-8,<svg [^>]*width="${Math.ceil(width)}" height="${Math.ceil(height)}">`));
    // Older browser engines don't know colors made from other colors, and a picture has no page to read them from.
    expect(picture).not.toMatch(/var\(--|color\(from|foreignObject/);
  }
});

test('a diagram leads nowhere, and a wrong one says what is wrong', async () => {
  const { svg } = await draw('flowchart LR\n  A --> B\n  click A href "https://evil.example"\n  click B "javascript:alert(1)"');
  expect(svg).not.toMatch(/evil\.example|javascript:/);
  expect(draw('flowchart LR\n  A --> [')).rejects.toThrow('line 2');
});

test('a page with the same title replaces the earlier one', () => {
  const m = (id: string, text: string, ok?: boolean): Message => ({ id, role: 'tool', tool: 'show_page', text, ok, at: 0 }) as Message;
  expect(pagesOf([m('1', 'Flow', true), m('2', 'Data', true), m('3', 'Flow', true), m('4', 'Failed', false), m('5', 'Data')]).map((p) => p.id)).toEqual(['3', '2']);
});
