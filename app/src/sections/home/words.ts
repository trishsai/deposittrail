import type { PriorityItem } from '../../lib/api/types';

/** A review row has room for a name and one quiet line. These are cut from the engine's own
 *  title; anything that does not fit a known shape keeps its whole title on the second line. */
const shapes: Partial<Record<PriorityItem['kind'], [RegExp, (m: string[]) => [string, string]]>> = {
  overdue_invoice: [/^(\S+) from (.+?) is /, ([, n, who]) => [who!, `${n} is late`]],
  broken_promise: [/^(.+?) (?:promised|did not)/, ([, who]) => [who!, 'Promise not kept']],
  missing_deposit: [/^(\w+) payout of .* has not arrived/, ([, who]) => [`${who} payout`, 'Not in the bank']],
  delayed_payout: [/^(\w+) payout of /, ([, who]) => [`${who} payout`, 'Running late']],
  duplicate_bill: [/^(.+?) bill (.+?) appears/, ([, who, n]) => [who!, `Bill ${n} twice`]],
  chargeback_deadline: [/^(\w+) dispute/, ([, who]) => [`${who} dispute`, 'Evidence due']],
};

const kinds: Partial<Record<PriorityItem['kind'], string>> = {
  missing_deposit: 'Missing deposit',
  delayed_payout: 'Late payout',
  unmatched_transfer: 'Unmatched transfer',
  unexplained_difference: 'Unexplained difference',
  duplicate_deposit: 'Duplicate deposit',
  unaccounted_refund: 'Refund to check',
  unusual_chargeback: 'Unusual dispute',
  processor_bank_mismatch: 'Bank and processor differ',
  duplicate_bill: 'Possible duplicate bill',
  duplicate_charge: 'Charged twice',
  missing_credit: 'Missing credit',
  price_increase: 'Price rise',
  new_fee: 'New fee',
  fee_increase: 'Fee rise',
  overdue_invoice: 'Late invoice',
  broken_promise: 'Broken promise',
  bill_due: 'Bill due',
  subscription_increase: 'Subscription rise',
  chargeback_deadline: 'Dispute deadline',
  three_way_mismatch: 'Bill does not match order',
  collision_week: 'Tight week',
  needs_review: 'Needs review',
};

export function rowWords(p: PriorityItem): { title: string; sub: string } {
  const shape = shapes[p.kind];
  const m = shape && p.title.match(shape[0]);
  if (shape && m) {
    const [title, sub] = shape[1](m as unknown as string[]);
    return { title, sub };
  }
  return { title: kinds[p.kind] ?? p.title, sub: p.title };
}
