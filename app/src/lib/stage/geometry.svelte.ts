import { reduced } from '../design/motion';
/** Geometry of the sculpted surface. One stage persists for the life of the
 *  window; sections only change its numbers, so its curve reshapes in place. */
export interface StageSpec {
  shelf: number;
  nestW: number;
  nestH: number;
  metrics?: number;
}
const HOME: StageSpec = { shelf: 0.497, nestW: 0.33, nestH: 0.29 };
export const specs: Record<string, StageSpec> = {
  home: HOME,
  in: { shelf: 0.48, nestW: 0.3, nestH: 0.25 },
  out: { shelf: 0.48, nestW: 0.31, nestH: 0.27 },
  cash: { shelf: 0.54, nestW: 0.36, nestH: 0.2 },
  fees: { shelf: 0.54, nestW: 0.34, nestH: 0.26 },
  recv: { shelf: 0.48, nestW: 0.31, nestH: 0.25 },
  subs: { shelf: 0.5, nestW: 0.3, nestH: 0.24 },
  disp: { shelf: 0.5, nestW: 0.32, nestH: 0.25 },
  records: { shelf: 0.5, nestW: 0.3, nestH: 0.24 },
  settings: { shelf: 0.3, nestW: 0.28, nestH: 0.22 },
  welcome: { shelf: 0.62, nestW: 0.26, nestH: 0.2 },
};
export const stage = $state({
  w: 0,
  h: 0,
  shelfY: 0,
  nestW: 0,
  nestH: 0,
  notch: { cx: 0, half: 88, depth: 66, run: 104 },
  section: 'home',
  receded: false,
  /** The sample tour sits beside search, so the notch widens to hold both. */
  tour: false,
  tint: null as string | null,
});
let raf = 0;
const target = () => {
  const s = specs[stage.section] ?? HOME;
  return {
    shelfY: Math.round(stage.h * s.shelf),
    nestW: Math.round(Math.min(286, Math.max(212, stage.w * s.nestW))),
    nestH: Math.round(Math.min(260, Math.max(188, stage.h * s.nestH))),
  };
};
export function layout(animate = false) {
  if (!stage.w) return;
  const to = target(),
    from = { shelfY: stage.shelfY, nestW: stage.nestW, nestH: stage.nestH };
  stage.notch = { cx: Math.round(stage.w * 0.5), half: 88, depth: 66, run: Math.min(104, stage.w * 0.11) };
  cancelAnimationFrame(raf);
  if (!animate || reduced() || !from.nestW) {
    Object.assign(stage, to);
    return;
  }
  const t0 = performance.now();
  const step = (t: number) => {
    const p = Math.min(1, (t - t0) / 460),
      e = 1 - Math.pow(1 - p, 4);
    stage.shelfY = from.shelfY + (to.shelfY - from.shelfY) * e;
    stage.nestW = from.nestW + (to.nestW - from.nestW) * e;
    stage.nestH = from.nestH + (to.nestH - from.nestH) * e;
    if (p < 1) raf = requestAnimationFrame(step);
  };
  raf = requestAnimationFrame(step);
}
export function goto(section: string) {
  if (section === stage.section) return;
  stage.section = section;
  layout(true);
}
export function resize(w: number, h: number) {
  stage.w = w;
  stage.h = h;
  layout(false);
}
