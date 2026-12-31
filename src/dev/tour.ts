/** Plays a morning and a whole task in the website's demo, with a drawn cursor, until the visitor takes over. */
import { pace, wait } from './pace';

const params = new URLSearchParams(location.search);
const TASK = 'The cart total ignores line discounts. Fix it and add a test.';

const css = document.createElement('style');
css.textContent = `
  html.bare .sidebar { display: none; }
  html.bare .shell { grid-template-columns: minmax(0, 1fr); }
  html.bare .canvas { margin: 0; border-radius: 0; }
  @media (max-width: 700px) {
    .sidebar { display: none; }
    .shell { grid-template-columns: minmax(0, 1fr); }
    .canvas { margin: 0; border-radius: 0; }
    .scroll { padding-top: 40px; }
  }
  .demo-cursor { position: fixed; left: 0; top: 0; z-index: 99; width: 22px; height: 22px; pointer-events: none; transition: transform 0.75s cubic-bezier(0.45, 0.05, 0.2, 1), opacity 0.3s; filter: drop-shadow(0 2px 3px rgba(0, 0, 0, 0.3)); }
  .demo-cursor svg { display: block; transform-origin: 3px 3px; transition: transform 0.12s; }
  .demo-cursor.down svg { transform: scale(0.8); }
  .demo-cursor::after { content: ''; position: absolute; left: -11px; top: -11px; width: 28px; height: 28px; border-radius: 50%; border: 2px solid var(--accent); opacity: 0; }
  .demo-cursor.down::after { animation: demo-press 0.45s ease-out; }
  @keyframes demo-press { from { opacity: 0.9; transform: scale(0.3); } to { opacity: 0; transform: scale(1.3); } }
`;
document.head.append(css);
document.documentElement.classList.toggle('bare', params.has('bare'));

// Scrolling something into view would also scroll the page around the demo.
if (window.parent !== window) {
  Element.prototype.scrollIntoView = function () {
    const box = this.closest('.scroll');
    if (box) box.scrollTop += this.getBoundingClientRect().top - box.getBoundingClientRect().top - 60;
  };
}

const tell = (message: Record<string, unknown>) => window.parent !== window && window.parent.postMessage({ tota: true, ...message }, location.origin);
let stopped = false;
const pause = async (ms: number) => {
  await wait(ms);
  if (stopped) throw new Error('stopped');
};
const until = async <T extends Element>(get: () => T | null | undefined): Promise<T> => {
  for (let i = 0; i < 600; i++) {
    const el = get();
    if (el) return el;
    await new Promise((r) => setTimeout(r, 40));
    if (stopped) break;
  }
  throw new Error('stopped');
};
const button = (text: string) => () => [...document.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.trim().startsWith(text) && !b.disabled);

async function play() {
  const from = Number(params.get('tour')) || 0;
  const cursor = document.createElement('div');
  cursor.className = 'demo-cursor';
  cursor.innerHTML = '<svg width="22" height="22" viewBox="0 0 22 22"><path d="M3 2.5 18 10l-6.6 1.7L8 18z" fill="#1c1b18" stroke="#fff" stroke-width="1.6" stroke-linejoin="round"/></svg>';
  document.body.append(cursor);
  const at = (x: number, y: number) => (cursor.style.transform = `translate(${x}px, ${y}px)`);
  at(innerWidth * 0.6, innerHeight * 0.55);

  const drive = () => {
    if (stopped) return;
    stopped = true;
    pace.skipping = false;
    cursor.remove();
    tell({ event: 'taken' });
  };
  for (const type of ['pointerdown', 'keydown']) window.addEventListener(type, (e) => e.isTrusted && drive(), true);

  const step = (n: number) => {
    pace.skipping = n < from;
    tell({ event: 'step', step: n });
  };
  const click = async (get: () => HTMLElement | null | undefined) => {
    const el = await until(get);
    const box = el.getBoundingClientRect();
    at(box.left + Math.min(box.width / 2, 60), box.top + box.height / 2);
    await pause(850);
    cursor.classList.add('down');
    await pause(160);
    (await until(get)).click();
    await pause(300);
    cursor.classList.remove('down');
  };

  try {
    step(0);
    if (!from) {
      await pause(2600);
      await click(button('Send reply'));
      await pause(1700);
      // Unfolded in place: a click on the row itself would leave Today, and the next step types into its message box.
      const review = await until(() => [...document.querySelectorAll<HTMLElement>('.run-fold')].find((r) => r.getAttribute('aria-label')?.includes('PR #209')));
      if (review.getAttribute('aria-expanded') !== 'true') await click(() => review);
      await pause(3200);
      document.querySelector('.scroll')!.scrollTo({ top: 0, behavior: 'smooth' });
    }

    step(1);
    const box = await until(() => document.querySelector<HTMLTextAreaElement>('.composer textarea:not(:disabled)'));
    await pause(900);
    const spot = box.getBoundingClientRect();
    at(spot.left + 40, spot.top + 14);
    await pause(900);
    const set = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!;
    for (let i = 1; i <= TASK.length; i++) {
      if (pace.skipping) i = TASK.length;
      set.call(box, TASK.slice(0, i));
      box.dispatchEvent(new Event('input', { bubbles: true }));
      await pause(28);
    }
    await pause(400);
    await click(() => document.querySelector<HTMLElement>('.access .picker-button'));
    await click(() => document.querySelector<HTMLElement>('.access .picker-list .plan'));
    await click(() => document.querySelector<HTMLButtonElement>('.send:not(:disabled)'));

    step(2);
    await until(() => document.querySelector('.gate'));
    await pause(2400);
    await click(button('Approve and start'));

    await until(() => document.querySelector('.decide'));

    step(3);
    await pause(1600);
    const scroll = document.querySelector('.scroll')!;
    for (let i = 0; i < 60 && !pace.skipping; i++) {
      scroll.scrollTop += 5;
      await pause(16);
    }
    await pause(2600);

    step(4);
    await click(button('Open pull request'));
    await pause(1500);
    await click(button('Push and open'));
    await until(() => [...document.querySelectorAll('.line.boxed')].find((l) => l.textContent?.includes('#218')));
    scroll.scrollTo({ top: 0, behavior: 'smooth' });
    await pause(6500);
    location.replace(`${location.pathname}?tour`);
  } catch {
    cursor.remove();
  }
}

if (params.has('tour')) void play();
else if (params.has('view')) {
  // One page, then whatever to press on it: ?view=Settings&press=Automation
  void (async () => {
    (await until(() => [...document.querySelectorAll<HTMLElement>('button.nav')].find((b) => b.textContent?.includes(params.get('view')!)))).click();
    for (const text of params.getAll('press')) {
      // The one before may still be folding away.
      await new Promise((r) => setTimeout(r, 600));
      (await until(() => [...document.querySelectorAll<HTMLElement>('main button, .canvas button')].find((b) => b.textContent?.includes(text)))).click();
    }
    // A task opens at its end. ?top shows its steps.
    // It goes there again while it loads.
    for (let i = 0; params.has('top') && i < 20; i++) {
      await new Promise((r) => setTimeout(r, 150));
      document.querySelector('.scroll')!.scrollTop = 0;
    }
  })();
}
