import type { BillSummary, DuplicateGroup, PriceChange, Surcharge } from '../../lib/api/types';
import { money, percent } from '../../lib/format';

/** Things worth a look before paying, built from what the engine flagged. */
export type Finding =
  | { key: string; kind: 'duplicate'; group: DuplicateGroup }
  | { key: string; kind: 'price'; change: PriceChange }
  | { key: string; kind: 'surcharge'; surcharge: Surcharge }
  | { key: string; kind: 'three'; bill: BillSummary };

export function findings(
  groups: DuplicateGroup[],
  prices: PriceChange[],
  extras: Surcharge[],
  bills: BillSummary[],
): Finding[] {
  const hidden = prices.filter((p) => p.hidden_by_pack_change),
    rose = prices.filter((p) => !p.hidden_by_pack_change && p.change_ppm > 0);
  return [
    ...groups.map((group, i) => ({ key: `d${i}`, kind: 'duplicate' as const, group })),
    ...hidden.map((change, i) => ({ key: `h${i}`, kind: 'price' as const, change })),
    ...bills
      .filter((b) => b.status !== 'paid' && b.status !== 'void' && b.flags.includes('quantity_mismatch'))
      // Copies of one bill are one delivery to check.
      .filter((b, i, all) => all.findIndex((x) => sameBill(x, b)) === i)
      .slice(0, 5)
      .map((bill) => ({ key: `t${bill.ref.id}`, kind: 'three' as const, bill })),
    ...extras.map((surcharge, i) => ({ key: `s${i}`, kind: 'surcharge' as const, surcharge })),
    ...rose.map((change, i) => ({ key: `r${i}`, kind: 'price' as const, change })),
  ];
}
const bare = (s: string | null) => (s ?? '').toLowerCase().replace(/[^a-z0-9]/g, '');
const sameBill = (a: BillSummary, b: BillSummary) =>
  a.ref.id === b.ref.id || (!!a.number && a.vendor_name === b.vendor_name && bare(a.number) === bare(b.number));
const title: Record<DuplicateGroup['kind'], string> = {
  bill: 'billed more than once',
  card_charge: 'charged twice',
  double_payment: 'paid twice',
};
export function describe(f: Finding) {
  switch (f.kind) {
    case 'duplicate': {
      const who = f.group.members.find((m) => m.counterparty)?.counterparty ?? f.group.members[0]?.description;
      return {
        icon: 'invoice',
        tone: 'gold' as const,
        title: `${who} ${title[f.group.kind]}`,
        label: 'At risk',
        value: money(f.group.exposure, { whole: true }),
      };
    }
    case 'price':
      return {
        icon: 'flour',
        tone: f.change.hidden_by_pack_change ? ('graphite' as const) : ('mist' as const),
        title: f.change.hidden_by_pack_change
          ? `${f.change.description}: smaller pack, same price`
          : `${f.change.description} costs more`,
        label: f.change.base_unit === 'each' ? 'Each' : `Per ${f.change.base_unit}`,
        value: '+' + percent(f.change.change_ppm, 0),
      };
    case 'surcharge':
      return {
        icon: 'fees',
        tone: 'mist' as const,
        title: `${f.surcharge.is_new ? 'New' : 'Changed'} ${f.surcharge.name.toLowerCase()}`,
        label: f.surcharge.vendor_name.split(' ')[0]!,
        value: money(f.surcharge.amount, { whole: true }),
      };
    case 'three':
      return {
        icon: 'gap',
        tone: 'mist' as const,
        title: `${f.bill.number ?? 'A bill'} does not match the delivery`,
        label: 'Billed',
        value: money(f.bill.amount, { whole: true }),
      };
  }
}
