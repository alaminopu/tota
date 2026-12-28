import type { Mermaid } from 'mermaid';

/** Draws a Mermaid diagram as a picture. A picture runs nothing and loads nothing, whoever wrote its text. */
const drawn = new Map<string, Promise<string>>();

export const isDark = () => document.documentElement.dataset.theme === 'dark';

export function draw(text: string, dark = isDark()): Promise<string> {
  const key = `${dark}:${text}`;
  let got = drawn.get(key);
  if (!got) {
    got = render(text, dark);
    drawn.set(key, got);
    got.catch(() => drawn.delete(key));
    if (drawn.size > 60) drawn.delete(drawn.keys().next().value!);
  }
  return got;
}

async function render(text: string, dark: boolean) {
  // Only loaded once there is something to draw.
  const { default: mermaid } = await import('mermaid');
  const css = getComputedStyle(document.documentElement);
  return drawWith(mermaid, text, look((name) => css.getPropertyValue(name).trim(), dark));
}

export async function drawWith(mermaid: Mermaid, text: string, config: ReturnType<typeof look>) {
  // A picture is a document of its own, so they can all have the same id.
  const { svg, width, height } = await mermaid.render('diagram', text.trim(), { config });
  return asPicture(svg, width, height);
}

/** Tota's own colors, written out so that an older browser engine shows them too. */
export function look(v: (name: string) => string, dark: boolean) {
  const line = dark ? '#8d887d' : '#8a867c';
  return {
    securityLevel: 'strict' as const,
    linkSchemes: [],
    output: { cssVariables: false },
    theme: 'base' as const,
    fontFamily: v('--sans'),
    themeVariables: {
      darkMode: dark, fontSize: '14px', background: v('--sheet'), lineColor: line, textColor: v('--ink'), titleColor: v('--ink'), nodeTextColor: v('--ink'),
      primaryColor: v('--accent-bg'), primaryBorderColor: v('--accent'), primaryTextColor: v('--ink'),
      secondaryColor: v('--sage-bg'), secondaryBorderColor: v('--sage'), secondaryTextColor: v('--ink'),
      tertiaryColor: v('--subtle'), tertiaryBorderColor: line, tertiaryTextColor: v('--ink'),
      clusterBkg: v('--subtle'), clusterBorder: line, edgeLabelBackground: v('--sheet'), flowchartEdgeLabelColor: v('--ink'),
      noteBkgColor: v('--amber-bg'), noteBorderColor: v('--amber'), noteTextColor: v('--ink'),
      actorBkg: v('--accent-bg'), actorBorder: v('--accent'), actorTextColor: v('--ink'), signalColor: v('--ink-2'), signalTextColor: v('--ink'),
      activationBkgColor: v('--violet-bg'), activationBorderColor: v('--violet'), labelBoxBkgColor: v('--violet-bg'), labelBoxBorderColor: v('--violet'), labelTextColor: v('--ink'), loopTextColor: v('--ink'),
    },
  };
}

/** With its size on it, because a picture without one is stretched to the space it gets. */
function asPicture(svg: string, width: number, height: number) {
  const sized = svg.replace(/^<svg\b[^>]*>/, (tag) => `${tag.slice(0, -1).replace(/\s(width|height)="[^"]*"/g, '')} width="${Math.ceil(width)}" height="${Math.ceil(height)}">`);
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(sized)}`;
}
