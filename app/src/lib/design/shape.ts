/** Panel outlines. Corners use long handles (continuous curvature) instead of
 *  circular arcs, matching the sculpted corners in the reference. */
const K = 0.7;
const f = (n: number) => Math.round(n * 100) / 100;
type P = [number, number];
const M = (p: P) => `M${f(p[0])} ${f(p[1])}`;
const L = (p: P) => `L${f(p[0])} ${f(p[1])}`;
const C = (a: P, b: P, c: P) => `C${f(a[0])} ${f(a[1])} ${f(b[0])} ${f(b[1])} ${f(c[0])} ${f(c[1])}`;

export function squircle(w: number, h: number, r: number, i = 0): string {
  r = Math.min(r, w / 2 - i, h / 2 - i);
  const h1 = r * (1 - K);
  const x = i,
    y = i,
    X = w - i,
    Y = h - i;
  return (
    M([x, y + r]) +
    C([x, y + h1], [x + h1, y], [x + r, y]) +
    L([X - r, y]) +
    C([X - h1, y], [X, y + h1], [X, y + r]) +
    L([X, Y - r]) +
    C([X, Y - h1], [X - h1, Y], [X - r, Y]) +
    L([x + r, Y]) +
    C([x + h1, Y], [x, Y - h1], [x, Y - r]) +
    'Z'
  );
}

/** Panel with one corner scooped out so a round control can sit in the bite. */
export function knobPanel(w: number, h: number, r: number, bite: number, side: 'tl' | 'tr', i = 0): string {
  const q = Math.min(26, bite * 0.42); // softness of the two shoulders
  const X = w - i,
    Y = h - i,
    h1 = r * (1 - K),
    b = bite,
    qh = q * 0.45;
  const tr =
    M([i, i + r]) +
    C([i, i + h1], [i + h1, i], [i + r, i]) +
    L([X - b - q, i]) +
    C([X - b - qh, i], [X - b, i + qh], [X - b, i + q]) +
    C([X - b, i + b * 0.72], [X - b * 0.72, i + b], [X - q, i + b]) +
    C([X - qh, i + b], [X, i + b + qh], [X, i + b + q]) +
    L([X, Y - r]) +
    C([X, Y - h1], [X - h1, Y], [X - r, Y]) +
    L([i + r, Y]) +
    C([i + h1, Y], [i, Y - h1], [i, Y - r]) +
    'Z';
  if (side === 'tr') return tr;
  return (
    M([X, i + r]) +
    C([X, i + h1], [X - h1, i], [X - r, i]) +
    L([i + b + q, i]) +
    C([i + b + qh, i], [i + b, i + qh], [i + b, i + q]) +
    C([i + b, i + b * 0.72], [i + b * 0.72, i + b], [i + q, i + b]) +
    C([i + qh, i + b], [i, i + b + qh], [i, i + b + q]) +
    L([i, Y - r]) +
    C([i, Y - h1], [i + h1, Y], [i + r, Y]) +
    L([X - r, Y]) +
    C([X - h1, Y], [X, Y - h1], [X, Y - r]) +
    'Z'
  );
}

export interface HeroSpec {
  r: number;
  notch?: { cx: number; half: number; depth: number; run: number };
  nest?: { w: number; h: number; from: number };
}

/** The stage: a notch dips under the search control, and a long S curve makes
 *  room for the nested tile at bottom left. `top` starts the shelf layer. */
export function hero(w: number, h: number, s: HeroSpec, top = 0): string {
  const r = s.r,
    h1 = r * (1 - K);
  let d = M([0, top + r]) + C([0, top + h1], [h1, top], [r, top]);
  if (s.notch && top === 0) {
    const { cx, half, depth, run } = s.notch,
      a = cx - half,
      b = cx + half;
    d +=
      L([a - run, 0]) +
      C([a - run * 0.46, 0], [a - run * 0.44, depth], [a + 8, depth]) +
      L([b - 8, depth]) +
      C([b + run * 0.44, depth], [b + run * 0.46, 0], [b + run, 0]);
  }
  d +=
    L([w - r, top]) +
    C([w - h1, top], [w, top + h1], [w, top + r]) +
    L([w, h - r]) +
    C([w, h - h1], [w - h1, h], [w - r, h]);
  if (!s.nest) return d + L([r, h]) + C([h1, h], [0, h - h1], [0, h - r]) + 'Z';
  const { w: nw, h: nh, from } = s.nest,
    y = h - nh,
    k = 58,
    k1 = k * (1 - K);
  d +=
    L([nw + k, h]) +
    C([nw + k1, h], [nw, h - k1], [nw, h - k]) +
    L([nw, y + k]) +
    C([nw, y + k1], [nw - k1, y], [nw - k * 1.05, y]);
  const m: P = [nw * 0.36, y - (y - from) * 0.42];
  d +=
    C([nw - k * 1.05 - nw * 0.2, y], [m[0] + nw * 0.17, m[1] + (y - from) * 0.27], m) +
    C([m[0] - nw * 0.2, m[1] - (y - from) * 0.3], [0, from + (y - from) * 0.24], [0, from]);
  return d + 'Z';
}
