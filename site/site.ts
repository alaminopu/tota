const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const demo = $<HTMLIFrameElement>('demo');
const steps = [...$('steps').children] as HTMLElement[];
const bird = document.querySelector('.bird')!;
const still = matchMedia('(prefers-reduced-motion: reduce)').matches;

// Each app is laid out at a comfortable size, then scaled to the space it has.
const fit = (box: HTMLElement, wide: [number, number], narrow: [number, number]) => {
  const draw = () => {
    const [w, h] = box.clientWidth < 620 ? narrow : wide;
    box.style.setProperty('--w', String(w));
    box.style.setProperty('--h', String(h));
    box.style.setProperty('--s', String(box.clientWidth / w));
  };
  draw();
  new ResizeObserver(draw).observe(box);
};
fit(demo.parentElement!, [1240, 780], [500, 760]);
document.querySelectorAll<HTMLElement>('.shot').forEach((s) => fit(s, s.classList.contains('tall') ? [1120, 780] : s.classList.contains('wide') ? [1120, 520] : [780, 640], [620, 560]));

// The pictures further down are the same live app, so they load once they are near.
const near = new IntersectionObserver(
  (all) => {
    for (const e of all.filter((x) => x.isIntersecting)) {
      const frame = e.target as HTMLIFrameElement;
      frame.src = frame.dataset.src!;
      near.unobserve(frame);
    }
  },
  { rootMargin: '600px' },
);
document.querySelectorAll('iframe[data-src]').forEach((f) => near.observe(f));

const note = $('note');
const intro = note.textContent!;
const mark = (n: number) =>
  steps.forEach((s, i) => {
    s.classList.toggle('on', i === n);
    s.classList.toggle('past', i < n);
    if (i === n) s.setAttribute('aria-current', 'step');
    else s.removeAttribute('aria-current');
  });
const play = (from: number) => {
  // Replaced, not followed, so the Back button still leaves the page.
  demo.contentWindow!.location.replace(new URL(`./demo/index.html?tour=${from}`, location.href));
  note.textContent = intro;
  mark(from);
};
const offer = (text: string, label: string) => {
  const again = document.createElement('button');
  again.type = 'button';
  again.textContent = label;
  again.onclick = () => play(0);
  note.replaceChildren(`${text} `, again);
};
steps.forEach((s, i) => (s.firstElementChild as HTMLButtonElement).addEventListener('click', () => play(i)));

window.addEventListener('message', (e) => {
  if (e.origin !== location.origin || e.source !== demo.contentWindow || !e.data?.tota) return;
  if (e.data.event === 'taken') {
    mark(-1);
    offer('You’re in control now. Nothing here is real, so press anything.', 'Replay the tour');
  } else if (e.data.event === 'step') {
    mark(e.data.step);
    bird.classList.remove('hop');
    void bird.getBoundingClientRect();
    bird.classList.add('hop');
  }
});
if (still) {
  demo.contentWindow!.location.replace(new URL('./demo/index.html', location.href));
  offer('This is the real interface with sample data and a scripted agent. Press anything, or', 'play the tour');
}

$('copy').addEventListener('click', async (e) => {
  const button = e.currentTarget as HTMLButtonElement;
  try {
    await navigator.clipboard.writeText($('commands').textContent!);
    button.textContent = 'Copied';
  } catch {
    getSelection()?.selectAllChildren($('commands'));
    button.textContent = 'Selected';
  }
  setTimeout(() => (button.textContent = 'Copy'), 1800);
});
