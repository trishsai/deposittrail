import type { PriorityItem } from '../../lib/api/types';

type Kind = PriorityItem['kind'];

/** A review row has room for a name and one quiet line, and the amount stands at its right. So the
 *  engine's title is cut into those two; a title of an unknown shape keeps to the second line whole. */
const shapes: Partial<Record<Kind, [RegExp, (...m: string[]) => [string, string]][]>> = {
  overdue_invoice: [
    [/^(\S+) to (.+) is (\d+ days?) late$/, (n, who, days) => [who, `${n}, ${days} late`]],
    [/^(\S+) to (.+) is (due .+)$/, (n, who, due) => [who, `${n}, ${due}`]],
  ],
  missing_deposit: [[/^(.+?) payout of .+ has not arrived$/, (who) => [`${who} payout`, 'Not in the bank']]],
  delayed_payout: [[/^(.+?) payout of .+ is late$/, (who) => [`${who} payout`, 'Running late']]],
  processor_bank_mismatch: [
    [/^(.+?) payout of .+ does not match the bank$/, (who) => [`${who} payout`, 'Differs from the bank']],
    [/^(.+?) records do not add up/, (who) => [`${who} records`, 'Do not add up to a payout']],
  ],
  unexplained_difference: [[/of a matched amount is unexplained$/, () => ['Matched deposit', 'Part is unexplained']]],
  unmatched_transfer: [
    [/^(\d+ deposits) from (.+) wait for you$/, (n, who) => [who, `${n} to approve`]],
    [/^(\d+ deposits) from (.+) are not explained$/, (n, who) => [who, `${n} not explained`]],
    [/^Confirm what the .+ deposit pays$/, () => ['Bank deposit', 'Confirm what it pays']],
    [/^Deposit of .+ needs a match$/, () => ['Bank deposit', 'Needs a match']],
  ],
  duplicate_deposit: [[/^A deposit of .+ appears twice$/, () => ['Bank deposit', 'Appears twice']]],
  unaccounted_refund: [[/^Refund of .+ is not in any payout$/, () => ['Refund', 'Not in any payout']]],
  unusual_chargeback: [[/^Unusual dispute of /, () => ['Unusual dispute', 'Look before you respond']]],
  duplicate_bill: [[/^(.+?) bill (.+) appears more than once$/, (who, n) => [who, `Bill ${n} appears twice`]]],
  duplicate_charge: [[/^(.+?) bill (.+) paid twice$/, (who, n) => [who, `Bill ${n} paid twice`]]],
  missing_credit: [[/^Credit (.+?) from (.+) not applied$/, (n, who) => [who, `Credit ${n} not applied`]]],
  price_increase: [[/^(.+) raised the price of (.+)$/, (who, what) => [who, `${what} costs more`]]],
  new_fee: [[/^New (.+?) fee: (.+)$/, (who, fee) => [who, `New: ${fee}`]]],
  fee_increase: [[/^(.+?) fee rose: (.+)$/, (who, fee) => [who, `${fee} rose`]]],
  subscription_increase: [
    [/^(.+) went up$/, (who) => [who, 'Costs more now']],
    [/^(.+) trial became a paid charge$/, (who) => [who, 'Trial became paid']],
  ],
  chargeback_deadline: [[/^(.+?) dispute evidence due (.+)$/, (who, day) => [`${who} dispute`, `Evidence due ${day}`]]],
};

const kinds: Partial<Record<Kind, string>> = {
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

export function rowWords(p: Pick<PriorityItem, 'kind' | 'title'>): { title: string; sub: string } {
  for (const [shape, words] of shapes[p.kind] ?? []) {
    const m = p.title.match(shape);
    if (m) {
      const [title, sub] = words(...m.slice(1));
      return { title, sub };
    }
  }
  return { title: kinds[p.kind] ?? p.title, sub: p.title };
}
