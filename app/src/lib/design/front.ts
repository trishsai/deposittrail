import { flushSync } from 'svelte';
import { reduced } from './motion';
import { applyTheme, isDark, theme, type Theme } from './theme.svelte';
import './front.css';

/** The change between light and dark. A front of brushed light crosses the window along a tilted,
 *  bending edge: it falls and leaves night above it, or lifts and leaves day below it. The old and
 *  new windows are the browser's own snapshots; the front only covers the seam between them. */
const MS = 1200;
const EASE = 'cubic-bezier(.46,.06,.24,1)';
const AIR = 72; // room above the edge for its glow
const TILT = 0.17; // rise over run, left to right
let running: ViewTransition | null = null;

/** The edge, as height above its left end, for x from 0 to 1. */
const edge = (x: number, w: number) => -x * w * TILT - Math.sin(x * Math.PI) * w * 0.035;
const steps = Array.from({ length: 25 }, (_, i) => i / 24);
/** Everything above the edge when its left end is at `y`. */
const above = (y: number, w: number) =>
  `polygon(0px ${-w}px, ${w}px ${-w}px, ${[...steps]
    .reverse()
    .map((x) => `${(x * w).toFixed(1)}px ${(y + edge(x, w)).toFixed(1)}px`)
    .join(', ')})`;

/** A sheet of silk hanging from the edge, fading out below, and the bright rim along the edge. Its left
 *  end starts at the window's top. The two shapes go to front.css as `--front-cut` and `--front-rim`. */
function cloth(w: number, depth: number) {
  const rise = Math.ceil(-Math.min(...steps.map((x) => edge(x, w))) + AIR);
  const tall = rise + depth;
  const line = steps.map((x) => `${(x * w).toFixed(1)} ${(rise + edge(x, w)).toFixed(1)}`).join('L');
  const rim =
    `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${tall}" fill="none">` +
    `<filter id="a" x="-10%" y="-30%" width="120%" height="160%"><feGaussianBlur stdDeviation="24"/></filter>` +
    `<filter id="b" x="-10%" y="-30%" width="120%" height="160%"><feGaussianBlur stdDeviation="1.4"/></filter>` +
    `<path d="M${line}" stroke="#4fb0e2" stroke-opacity=".62" stroke-width="56" filter="url(#a)"/>` +
    `<path d="M${line}" stroke="#e9f9ff" stroke-width="4.5" filter="url(#b)"/></svg>`;
  const el = document.createElement('div');
  el.className = 'cold-front';
  el.setAttribute('aria-hidden', 'true');
  el.innerHTML = '<i class="silk"></i><i class="rim"></i>';
  const vars = {
    '--front-top': `${-rise}px`,
    '--front-tall': `${tall}px`,
    '--front-cut': `path('M${line}L${w} ${tall}L0 ${tall}Z')`,
    '--front-rim': `url("data:image/svg+xml,${encodeURIComponent(rim)}")`,
  };
  const style = document.documentElement.style;
  for (const [k, v] of Object.entries(vars)) style.setProperty(k, v);
  return {
    el,
    rise,
    done: () => {
      el.remove();
      for (const k of Object.keys(vars)) style.removeProperty(k);
    },
  };
}

export function changeTheme(choice: Theme) {
  if (isDark(choice) === theme.dark) return applyTheme(choice);
  running?.skipTransition();
  document.querySelector('.cold-front')?.remove();
  const root = document.documentElement;
  const night = isDark(choice);
  const w = innerWidth,
    h = innerHeight;

  if (reduced()) {
    root.dataset.front = 'still';
    const t = document.startViewTransition?.(() => flushSync(() => applyTheme(choice)));
    if (!t) return applyTheme(choice);
    void t.finished.finally(() => delete root.dataset.front);
    return;
  }

  const depth = Math.round(Math.max(420, h * 0.62));
  const from = -depth,
    to = h + w * TILT + w * 0.04;

  // Older web views have no snapshots. The silk covers the whole window instead, and the colours
  // change behind it.
  if (!document.startViewTransition) {
    const { el, rise, done } = cloth(w, h + w * 0.5);
    document.body.append(el);
    const top = -(h + w * 0.5),
      full = rise - w * 0.02;
    const path = night ? [top, full - w * 0.1, to] : [to, full - w * 0.1, top];
    const run = el.animate(
      path.map((y) => ({ transform: `translateY(${y}px)` })),
      { duration: MS, easing: 'linear', fill: 'both' },
    );
    setTimeout(() => applyTheme(choice), MS / 2);
    void run.finished.finally(done);
    return;
  }

  root.dataset.front = night ? 'night' : 'dawn';
  const { el, done } = cloth(w, depth);
  const t = document.startViewTransition(() => {
    flushSync(() => applyTheme(choice));
    document.body.append(el);
  });
  running = t;
  t.ready.then(
    () => {
      const play = (frames: Keyframe[], pseudoElement: string) =>
        root.animate(night ? frames : frames.reverse(), { duration: MS, easing: EASE, fill: 'both', pseudoElement });
      // The dark window is always the one above the edge.
      play(
        [{ clipPath: above(from, w) }, { clipPath: above(to, w) }],
        night ? '::view-transition-new(root)' : '::view-transition-old(root)',
      );
      const fall = [{ translate: `0 ${from}px` }, { translate: `0 ${to}px` }];
      play([...fall], '::view-transition-group(front)');
      play([...fall], '::view-transition-group(rim)');
    },
    () => {},
  );
  void t.finished.finally(() => {
    el.remove();
    if (running !== t) return;
    done();
    running = null;
    delete root.dataset.front;
  });
}
