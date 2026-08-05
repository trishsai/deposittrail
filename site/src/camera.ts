/* The camera's maths, shared by the page and the capture script so that the sharp
   tiles cover exactly what the camera shows. Rects are fractions of the app window. */
export type Rect = { x: number; y: number; w: number; h: number };
export type Cam = { z: number; cx: number; cy: number };

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
const hold = (z: number, cx: number, cy: number): Cam => ({
  z,
  cx: clamp(cx, 0.5 / z, 1 - 0.5 / z),
  cy: clamp(cy, 0.5 / z, 1 - 0.5 / z),
});

export const WHOLE: Cam = { z: 1, cx: 0.5, cy: 0.5 };

/** Frames a rect with a little air round it. */
export const aim = (r: Rect): Cam =>
  hold(clamp(Math.min(1 / r.w, 1 / r.h) * 0.94, 1, 2.4), r.x + r.w / 2, r.y + r.h / 2);

export const visible = ({ z, cx, cy }: Cam): Rect => ({ x: cx - 0.5 / z, y: cy - 0.5 / z, w: 1 / z, h: 1 / z });

export const smooth = (u: number) => u * u * u * (u * (u * 6 - 15) + 10);

/** `dip` pulls back mid-move, which hides the change of screen inside a move of the camera. */
export function between(a: Cam, b: Cam, u: number, dip: number): Cam {
  const s = smooth(u);
  const z = (a.z + (b.z - a.z) * s) * (1 - dip * Math.sin(Math.PI * s));
  return hold(Math.max(1, z), a.cx + (b.cx - a.cx) * s, a.cy + (b.cy - a.cy) * s);
}
