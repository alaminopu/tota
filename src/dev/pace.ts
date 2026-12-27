/** Time in the demo. It stands still while the demo is off screen, and runs ahead when skipping to a step. */
export const pace = { skipping: false };

let seen = true;
new IntersectionObserver(([e]) => (seen = e.isIntersecting)).observe(document.documentElement);

export async function wait(ms: number) {
  for (let left = ms; left > 0 && !pace.skipping; ) {
    const step = Math.min(left, 50);
    await new Promise((r) => setTimeout(r, step));
    if (seen && !document.hidden) left -= step;
  }
  // Always let the page draw once.
  await new Promise((r) => setTimeout(r, 0));
}
