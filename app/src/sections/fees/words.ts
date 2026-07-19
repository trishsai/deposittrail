import type { FeeKind, PeriodKind } from '../../lib/api/types';
import { money } from '../../lib/format';

/** A rate in parts per million as money out of every 100: 35332 is `$3.53`. Display only. */
export const per100 = (ppm: number, currency = 'USD') => money({ minor: Math.round(ppm / 100), currency });

/** Company suffixes dropped from pill labels. The full name stays in titles and tooltips. */
export const shortName = (n: string) => n.replace(/\s+(Merchant Services|Payment Services|Payments|Inc\.?|LLC)$/i, '');

export const kindName: Record<FeeKind, string> = {
  transaction: 'Transaction fees',
  transaction_percent: 'Percentage of each sale',
  transaction_fixed: 'Fixed fee per sale',
  monthly: 'Monthly fee',
  dispute: 'Dispute fee',
  adjustment: 'Adjustments',
  instant_payout: 'Instant payout fee',
  refund_fee_returned: 'Fees returned on refunds',
  other: 'Other fees',
};
export const periods: { id: PeriodKind; label: string }[] = [
  { id: 'month', label: 'Month' },
  { id: 'quarter', label: 'Quarter' },
  { id: 'year', label: '12 months' },
];

/** `12.5` as minor units or parts per million, without floating point. `null` if not a number. */
export function decimal(text: string, places: number): number | null {
  const m = /^\s*\$?\s*(\d{1,9}(?:,\d{3})*)?(?:\.(\d+))?\s*%?\s*$/.exec(text);
  if (!m || (!m[1] && !m[2]) || (m[2]?.length ?? 0) > places) return null;
  return Number((m[1] ?? '0').replace(/,/g, '')) * 10 ** places + Number((m[2] ?? '').padEnd(places, '0'));
}
/** The reverse, for filling a field: 27500 with 4 places is `2.75`. */
export function plain(value: number, places: number, min = 2): string {
  const s = String(value).padStart(places + 1, '0');
  const frac = s.slice(-places).replace(/0+$/, '').padEnd(min, '0');
  return s.slice(0, -places) + (frac ? '.' + frac : '');
}
