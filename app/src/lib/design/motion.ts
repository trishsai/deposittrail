export const reduced = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
export const ease = {
  camera: 'cubic-bezier(.7,0,.16,1)',
  arrive: 'cubic-bezier(.23,1,.32,1)',
  drawer: 'cubic-bezier(.32,.72,0,1)',
};
export const dur = { press: 110, quick: 180, move: 340, open: 520, camera: 760 };

/**
 * Calls `draw` with 0 to 1 on every frame for `ms`, and returns a way to stop.
 * The clock starts at the first frame's own time: a frame can carry a time from before it was asked for, when the
 * computer is busy, and progress must never be less than nothing.
 */
export function play(ms: number, draw: (p: number) => void) {
  let raf = 0,
    t0: number | undefined;
  const step = (t: number) => {
    t0 ??= t;
    const p = Math.min(1, Math.max(0, (t - t0) / ms));
    draw(p);
    if (p < 1) raf = requestAnimationFrame(step);
  };
  raf = requestAnimationFrame(step);
  return () => cancelAnimationFrame(raf);
}

/** Runs a value toward a target; a new target continues from the current value. */
export function tween(set: (v: number) => void, start = 0) {
  let v = start,
    stop = () => {};
  return {
    get value() {
      return v;
    },
    to(target: number, ms = 900) {
      stop();
      if (reduced() || ms === 0) {
        v = target;
        set(v);
        return;
      }
      const from = v;
      stop = play(ms, (p) => {
        v = from + (target - from) * (1 - Math.pow(1 - p, 3.2));
        set(v);
      });
    },
    stop() {
      stop();
    },
  };
}
export const money = (minor: number, o: { cents?: boolean; sign?: boolean } = {}) => {
  const s = new Intl.NumberFormat('en-US', {
    style: 'currency',
    currency: 'USD',
    minimumFractionDigits: o.cents === false ? 0 : 2,
    maximumFractionDigits: o.cents === false ? 0 : 2,
  }).format(Math.abs(minor) / 100);
  return (minor < 0 ? '−' : o.sign ? '+' : '') + s;
};
