import type { Route, RouteLink, RouteStage, StageKind } from '../api/types';
import { day, money } from '../format';

/** Shared geometry for the money route: cards overlap while a link holds and part where it does not. */
export const LAP = 0.67;
const APART = 1.13;
export const broken = (l: RouteLink | undefined) => !!l && l.state !== 'matched' && l.state !== 'in_transit';
const step = (l: RouteLink | undefined) => (broken(l) ? APART : LAP);
const units = (links: RouteLink[]) => 1 + links.reduce((n, l) => n + step(l), 0);

export const cardWidth = (links: RouteLink[], width: number) =>
  Math.max(132, Math.min(Math.max(204, width * 0.19), (width - 210) / units(links)));

/** Card centres, measured from the middle of the fan. */
export function centres(count: number, links: RouteLink[], cw: number): number[] {
  const x = [0];
  for (let i = 1; i < count; i++) x.push((x[i - 1] ?? 0) + cw * step(links[i - 1]));
  const mid = (x.at(-1) ?? 0) / 2;
  return x.map((v) => v - mid);
}

/** What is missing: a payout that never came, or a deposit nothing accounts for. */
export const stateName = (r: Route): string | undefined =>
  r.state !== 'missing' ? undefined : r.ref.kind === 'payout' ? 'Not arrived' : 'Unexplained';

/** What the opening between two cards says. */
export function gapLabel(link: RouteLink, next: RouteStage | undefined): string {
  const diff = link.difference.minor ? money({ ...link.difference, minor: Math.abs(link.difference.minor) }) : '';
  if (link.state === 'uncertain') return 'Needs your call';
  if (link.state === 'partial') return diff ? `${diff} unexplained` : 'Partly explained';
  if (next?.stage === 'bank') return diff ? `${diff} not landed` : 'Not landed';
  return 'No record';
}

export const stageLook: Record<StageKind, { mat: string; icon: string }> = {
  sale: { mat: 'm-champagne', icon: 'sale' },
  processor: { mat: 'm-iris', icon: 'processor' },
  payout: { mat: 'm-tide', icon: 'payout' },
  bank: { mat: 'm-pearl', icon: 'bank' },
};

/** What an owner calls a payout: "Square payout, Dec 12". The processor's own identifier stays
 *  in the opened record. Titles that are not payouts are returned as they are. */
export function payoutTitle(title: string, date?: string | null): string {
  const m = title.match(/^(.*\bpayout)\s+[\w-]*\d[\w-]*$/i);
  return m ? m[1]! + (date ? `, ${day(date)}` : '') : title;
}
export const routeTitle = (r: Route) =>
  payoutTitle(r.title, r.stages.find((s) => s.stage === 'payout')?.date ?? r.date);
