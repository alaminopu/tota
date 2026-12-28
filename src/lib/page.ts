import type { Message } from './types';
import { draw } from './diagram';

/** The pages of a task, one for each title. A later one with the same title replaced the earlier. */
export function pagesOf(messages: Message[]): Message[] {
  const all = new Map<string, Message>();
  for (const m of messages) {
    if (!isPage(m)) continue;
    // The newest is last, also when it is a page that was there before.
    all.delete(m.text);
    all.set(m.text, m);
  }
  return [...all.values()];
}
export const isPage = (m: Message) => m.tool === 'show_page' && m.ok === true;

/** Even without the frame's own locks, a page can't load or send anything. */
const POLICY = "default-src 'none'; img-src data:; style-src 'unsafe-inline'";
const TOKENS = ['--sheet', '--subtle', '--hover', '--ink', '--ink-2', '--ink-3', '--line', '--line-2', '--accent', '--accent-bg', '--accent-ink', '--amber', '--amber-bg', '--sage', '--sage-bg', '--coral', '--coral-bg', '--violet', '--violet-bg', '--sans', '--mono'];

/** What the page is made of, as told to the agent in `show_page`. */
const LOOK = `
*{box-sizing:border-box}
html,body{margin:0;background:transparent}
body{padding:2px 2px 28px;color:var(--ink);font:15px/1.6 var(--sans);overflow-wrap:break-word;-webkit-font-smoothing:antialiased}
body>:first-child{margin-top:0}
h1{font-size:22px;line-height:1.25;margin:0 0 10px;letter-spacing:-.01em}h2{font-size:17px;line-height:1.3;margin:34px 0 10px}h3{font-size:14.5px;margin:20px 0 6px}
p,ul,ol{margin:0 0 12px;max-width:76ch}li{margin:3px 0}
.lead{font-size:16.5px;line-height:1.5;color:var(--ink-2)}
small,.dim{color:var(--ink-3)}
code{font:12.5px/1.5 var(--mono);background:var(--hover);border-radius:5px;padding:1px 5px;overflow-wrap:anywhere}
pre{font:12.5px/1.5 var(--mono);margin:0 0 14px;padding:12px 14px;border:1px solid var(--line);border-radius:10px;background:var(--subtle);overflow-x:auto}pre code{padding:0;background:none;overflow-wrap:normal}
table{width:100%;margin:0 0 16px;border-collapse:collapse;font-size:13.5px}th{font-weight:600;text-align:left;color:var(--ink-2)}th,td{padding:8px 10px;border-bottom:1px solid var(--line);vertical-align:top}
figure{margin:16px 0 20px}figcaption{margin-top:8px;font-size:12.5px;color:var(--ink-3);text-align:center}
.diagram{margin:14px 0;padding:18px;border:1px solid var(--line);border-radius:12px;text-align:center;overflow-x:auto}figure .diagram{margin:0}
.diagram img{max-width:100%;height:auto;vertical-align:middle}
.broken{text-align:left}.broken p{color:var(--ink-3);font-size:13px}
img,svg{max-width:100%}
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(220px,1fr));gap:12px;margin:14px 0 18px}
.card{padding:14px 16px;border:1px solid var(--line-2);border-radius:12px}.card>:first-child{margin-top:0}.card>:last-child{margin-bottom:0}
.note{margin:14px 0;padding:11px 14px;border-radius:10px;background:var(--accent-bg)}.note>:last-child{margin-bottom:0}
.good{background:var(--sage-bg)}.warn{background:var(--amber-bg)}.bad{background:var(--coral-bg)}
.tag{display:inline-block;padding:1px 8px;border-radius:99px;background:var(--hover);font-size:12px;font-weight:550}.tag.good{background:var(--sage-bg);color:var(--sage)}.tag.warn{background:var(--amber-bg);color:var(--amber)}.tag.bad{background:var(--coral-bg);color:var(--coral)}
.steps{padding:0;list-style:none;counter-reset:s}.steps>li{position:relative;margin:0;padding:0 0 16px 38px;counter-increment:s}.steps>li::before{content:counter(s);position:absolute;left:0;top:0;width:24px;height:24px;border-radius:50%;background:var(--accent-bg);color:var(--accent-ink);font:600 12px/24px var(--sans);text-align:center}.steps>li:not(:last-child)::after{content:'';position:absolute;left:12px;top:29px;bottom:4px;width:1px;background:var(--line-2)}
details{margin:10px 0;padding:10px 14px;border:1px solid var(--line);border-radius:10px}summary{font-weight:600;cursor:pointer}details[open]>summary{margin-bottom:8px}
`;

export const wrap = (body: string, vars: string, dark: boolean) =>
  `<!DOCTYPE html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${POLICY}"><style>:root{color-scheme:${dark ? 'dark' : 'light'};${vars}}${LOOK}</style></head><body>${body}</body></html>`;

const ACTIVE = 'script,noscript,template,iframe,frame,frameset,object,embed,portal,base,link,meta,form,input,button,textarea,select,audio,video,source,title';

/** The page ready for its frame: nothing active in it, and its diagrams drawn. `broken` says why some could not be. */
export async function prepare(html: string, dark: boolean): Promise<{ html: string; broken: string[] }> {
  const broken: string[] = [];
  const doc = new DOMParser().parseFromString(html, 'text/html');
  // A page may bring styles of its own.
  const styles = [...doc.head.querySelectorAll('style')].map((s) => s.outerHTML).join('');
  doc.querySelectorAll(ACTIVE).forEach((e) => e.remove());
  for (const e of doc.querySelectorAll('*'))
    for (const { name } of [...e.attributes]) if (/^(on|srcdoc|srcset|action|formaction|target|ping)/i.test(name) || /href$/i.test(name) && !(e.namespaceURI?.endsWith('svg') && e.getAttribute(name)!.startsWith('#'))) e.removeAttribute(name);
  await Promise.all(
    [...doc.querySelectorAll('pre.mermaid, div.mermaid, pre > code.language-mermaid')].map(async (e) => {
      const at = e.matches('code') ? e.parentElement! : e;
      const area = doc.createElement('textarea');
      // Its line breaks are tags, which are part of the diagram's text.
      area.innerHTML = e.innerHTML.replace(/<br\s*\/?>/gi, '&lt;br/&gt;');
      const text = area.value;
      const box = doc.createElement('div');
      box.className = 'diagram';
      try {
        const img = doc.createElement('img');
        img.src = await draw(text, dark);
        img.alt = at.getAttribute('aria-label') ?? 'Diagram';
        box.append(img);
      } catch (e) {
        broken.push(`${text.trim()}\n\n${e instanceof Error ? e.message : e}`);
        box.classList.add('broken');
        const why = doc.createElement('p'), pre = doc.createElement('pre');
        why.textContent = 'This diagram could not be drawn. This is its text:';
        pre.textContent = text.trim();
        box.append(why, pre);
      }
      at.replaceWith(box);
    }),
  );
  const css = getComputedStyle(document.documentElement);
  return { html: wrap(styles + doc.body.innerHTML, TOKENS.map((t) => `${t}:${css.getPropertyValue(t).trim()}`).join(';'), dark), broken };
}
