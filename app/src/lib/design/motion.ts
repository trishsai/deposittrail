export const reduced = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
export const ease = {
  camera: 'cubic-bezier(.7,0,.16,1)',
  arrive: 'cubic-bezier(.23,1,.32,1)',
  drawer: 'cubic-bezier(.32,.72,0,1)',
};
export const dur = { press: 110, quick: 180, move: 340, open: 520, camera: 760 };

/** Runs a value toward a target; a new target continues from the current value. */
export function tween(set: (v: number) => void, start = 0) {
  let v = start,
    raf = 0;
  return {
    get value() {
      return v;
    },
    to(target: number, ms = 900) {
      cancelAnimationFrame(raf);
      if (reduced() || ms === 0) {
        v = target;
        set(v);
        return;
      }
      const from = v,
        t0 = performance.now();
      const step = (t: number) => {
        const p = Math.min(1, (t - t0) / ms),
          e = 1 - Math.pow(1 - p, 3.2);
        v = from + (target - from) * e;
        set(v);
        if (p < 1) raf = requestAnimationFrame(step);
      };
      raf = requestAnimationFrame(step);
    },
    stop() {
      cancelAnimationFrame(raf);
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
