import { aim, between, smooth, WHOLE, type Cam } from './camera';
import { rects } from './shots.json';

/* ---- larger pictures for the questions ---- */
const peek = document.querySelector<HTMLDialogElement>('.peek')!;
for (const a of document.querySelectorAll<HTMLAnchorElement>('.asks a')) {
  a.addEventListener('click', (e) => {
    if (e.metaKey || e.ctrlKey || e.shiftKey) return;
    e.preventDefault();
    const picture = a.querySelector('picture')!.cloneNode(true) as HTMLPictureElement;
    for (const s of picture.querySelectorAll('source')) s.sizes = '(min-width: 1000px) 928px, 94vw';
    picture.querySelector('img')!.alt = a.dataset.alt ?? '';
    peek.querySelector('div')!.replaceChildren(picture);
    peek.showModal();
  });
}
peek.addEventListener('click', (e) => e.target === peek && peek.close());

/* ---- the camera ---- */
const moving = matchMedia('(min-width: 900px) and (min-height: 620px) and (prefers-reduced-motion: no-preference)');
const $ = <T extends HTMLElement>(s: string) => document.querySelector<T>(s)!;
const journey = $('.journey');
const stage = $('.stage');
const hero = $('.hero');
const lens = $('.lens');
const world = $('.world');
const end = $('.end');
const lip = document.querySelector<SVGPathElement>('.lip path')!;
const scenes = [...document.querySelectorAll<HTMLElement>('.scene')];
const stops = [...document.querySelectorAll<HTMLElement>('.stop')];
const buttons = [...document.querySelectorAll<HTMLButtonElement>('.dots button')];

const cams: Cam[] = [WHOLE, aim(rects.route.focus), aim(rects.fees.focus), aim(rects.cash.focus), WHOLE];
const sceneAt = [0, 0, 1, 2, 0];
const LAST = cams.length - 1;

type Box = { x: number; y: number; s: number };
let boxes: Box[] = [];
let size = { w: 1, h: 1 };
let target = 0;
let now = 0;
let speed = 0;
let frame = 0;
let then = 0;

const clamp = (v: number, lo = 0, hi = 1) => Math.min(hi, Math.max(lo, v));
const travel = () => journey.offsetHeight - stage.offsetHeight;
const top = () => journey.getBoundingClientRect().top + scrollY;

/* Where the window sits at each stop, as a shift and scale of its resting place. */
function measure() {
  const w = lens.offsetWidth;
  const h = lens.offsetHeight;
  const ratio = w / h;
  const view = { w: stage.clientWidth, h: stage.clientHeight };
  size = { w, h };
  const fit = (y: number, height: number): Box => {
    const width = Math.min(view.w - 48, height * ratio, 1280);
    return { x: (view.w - width) / 2 - lens.offsetLeft, y: y - lens.offsetTop, s: width / w };
  };
  const under = hero.offsetHeight + 24;
  const rest = { x: 0, y: 0, s: 1 };
  boxes = [fit(under, view.h - under - 76), rest, rest, rest, fit(84, view.h - 84 - 190)];
}

/* Scroll holds briefly at each stop, then moves the camera to the next. */
function wanted() {
  const u = clamp((scrollY - top()) / travel()) * LAST;
  const k = Math.min(LAST - 1, Math.floor(u));
  return k + clamp((u - k - 0.14) / 0.72);
}

/* The S edge a new screen arrives behind, as points across the window in percent. */
function sEdge(p: number, fromRight: boolean): [number, number][] {
  const lean = 0.22;
  return Array.from({ length: 17 }, (_, n) => {
    const y = n / 16;
    const x = (fromRight ? 1 - p * (1 + lean) : p * (1 + lean) - lean) + lean * smooth(y);
    return [+(x * 100).toFixed(2), +(y * 100).toFixed(2)];
  });
}

function show(t: number) {
  const k = Math.min(LAST - 1, Math.floor(t));
  const u = t - k;
  const a = sceneAt[k]!;
  const b = sceneAt[k + 1]!;
  const s = smooth(u);
  const from = boxes[k]!;
  const to = boxes[k + 1]!;
  const mix = (p: number, q: number) => p + (q - p) * s;
  lens.style.transform = `translate(${mix(from.x, to.x)}px, ${mix(from.y, to.y)}px) scale(${mix(from.s, to.s)})`;

  const c = between(cams[k]!, cams[k + 1]!, u, a === b ? 0 : 0.16);
  world.style.transform = `translate(${(0.5 - c.z * c.cx) * size.w}px, ${(0.5 - c.z * c.cy) * size.h}px) scale(${c.z})`;

  // The screen changes behind the app's S curve, which sweeps across while the camera moves.
  const sweep = smooth(clamp((u - 0.18) / 0.64));
  let line = '';
  scenes.forEach((el, i) => {
    el.style.opacity = i === a || i === b ? '1' : '0';
    el.style.clipPath = '';
    if (a === b || i !== Math.max(a, b)) return;
    // The upper layer either sweeps in over the screen or sweeps off it.
    const shown = i === b ? sweep : 1 - sweep;
    if (shown <= 0) el.style.opacity = '0';
    if (shown <= 0 || shown >= 1) return;
    const points = sEdge(shown, i === b);
    const far = i === b ? '200% 100%, 200% 0%' : '-100% 100%, -100% 0%';
    el.style.clipPath = `polygon(${points.map(([x, y]) => `${x}% ${y}%`).join(', ')}, ${far})`;
    line = `M${points.map((q) => q.join(' ')).join('L')}`;
  });
  lip.setAttribute('d', line);

  const intro = clamp(1 - t * 2.4);
  hero.style.opacity = String(intro);
  hero.style.transform = `translateY(${-28 * (1 - intro)}px)`;
  hero.style.visibility = intro ? '' : 'hidden';
  stops.forEach((el, i) => (el.style.opacity = String(clamp(1.3 - Math.abs(t - i - 1) * 2.6))));
  const out = clamp((t - 3.6) * 2.5);
  end.style.opacity = String(out);
  end.style.visibility = out ? 'visible' : 'hidden';
  const here = Math.round(t);
  buttons.forEach((el, i) =>
    i === here ? el.setAttribute('aria-current', 'step') : el.removeAttribute('aria-current'),
  );
}

/* A critically damped follow: close behind the scroll, never past it. */
function tick(time: number) {
  const dt = Math.min(0.032, (time - then) / 1000);
  then = time;
  const w = 16;
  const x = now - target;
  const k = (speed + w * x) * dt;
  const e = Math.exp(-w * dt);
  now = target + (x + k) * e;
  speed = (speed - w * k) * e;
  const still = Math.abs(now - target) < 0.0004 && Math.abs(speed) < 0.004;
  if (still) now = target;
  show(now);
  frame = still ? 0 : requestAnimationFrame(tick);
}
function follow() {
  if (!moving.matches) return;
  target = wanted();
  if (!frame) {
    then = performance.now();
    frame = requestAnimationFrame(tick);
  }
}

/* The other screens and the sharp tiles load once the first view is up. */
let rest = false;
function loadRest() {
  if (rest || !moving.matches) return;
  rest = true;
  for (const el of lens.querySelectorAll<HTMLSourceElement | HTMLImageElement>('[data-srcset], [data-src]')) {
    if (el.dataset.srcset) el.srcset = el.dataset.srcset;
    if (el instanceof HTMLImageElement && el.dataset.src) {
      el.loading = 'eager';
      el.src = el.dataset.src;
    }
  }
}

function arrange() {
  cancelAnimationFrame(frame);
  frame = 0;
  if (!moving.matches) {
    for (const el of [lens, world, hero, end, ...scenes, ...stops]) el.removeAttribute('style');
    return;
  }
  measure();
  target = now = wanted();
  speed = 0;
  show(now);
  lens.classList.add('ready');
}

buttons.forEach((b, i) =>
  b.addEventListener('click', () => {
    loadRest();
    scrollTo({ top: top() + (travel() * i) / LAST, behavior: 'smooth' });
  }),
);
addEventListener('scroll', () => (loadRest(), follow()), { passive: true });
addEventListener('resize', arrange);
moving.addEventListener('change', () => (arrange(), loadRest()));
document.fonts.ready.then(arrange);
arrange();
const later = () => ('requestIdleCallback' in window ? requestIdleCallback(loadRest) : setTimeout(loadRest, 200));
if (document.readyState === 'complete') later();
else addEventListener('load', later, { once: true });
