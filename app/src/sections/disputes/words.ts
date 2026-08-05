import type { ChargebackSummary, EvidenceKind } from '../../lib/api/types';
import { day, plural } from '../../lib/format';

/** Card titles are short so none is ever cut; the checklist uses the full label. */
export const shortKind: Record<EvidenceKind, string> = {
  order: 'Order',
  invoice: 'Invoice',
  receipt: 'Receipt',
  delivery_proof: 'Delivery',
  customer_message: 'Messages',
  payment_record: 'Payment',
  processor_notice: 'Notice',
  other: 'Other',
};
export const howToGet: Record<EvidenceKind, string> = {
  order: 'Find the order in your till or shop system and attach it.',
  invoice: 'Attach the invoice you gave the customer.',
  receipt: 'Attach the receipt, or a photo of the signed slip.',
  delivery_proof: 'Ask your courier for the signed delivery note, or attach a photo taken at handover.',
  customer_message: 'Save the emails or texts with the customer as a file and attach it.',
  payment_record: 'Import the processor export that lists this charge.',
  processor_notice: 'Download the notice from your processor dashboard and attach it.',
  other: 'Attach anything else that supports your side.',
};
const reasons: Record<string, string> = {
  product_not_received: 'customer says it never arrived',
  product_unacceptable: 'customer says it was not as described',
  fraudulent: 'customer says they did not make the payment',
  duplicate: 'customer says they were charged twice',
  credit_not_processed: 'customer says a refund is owed',
  subscription_canceled: 'customer says it had been canceled',
};
export const reasonText = (r: string | null) => (r ? (reasons[r] ?? r.replace(/_/g, ' ')) : 'no reason given');

export const statusText: Record<ChargebackSummary['status'], string> = {
  needs_response: 'Needs your reply',
  under_review: 'Under review',
  won: 'Won',
  lost: 'Lost',
  unknown: 'Status not stated',
};
const words = ['No', 'One', 'Two', 'Three', 'Four', 'Five', 'Six', 'Seven', 'Eight', 'Nine'];
export function headline(c: ChargebackSummary): string {
  if (c.status === 'won') return 'This case was won';
  if (c.status === 'lost') return 'This case was lost';
  if (c.status === 'under_review') return 'Waiting for the decision';
  const n = c.evidence_required - c.evidence_present;
  if (n <= 0) return 'The packet is ready to check';
  return `${words[n] ?? n} ${n === 1 ? 'document is' : 'documents are'} missing`;
}
export const open = (c: ChargebackSummary) => c.status === 'needs_response' || c.status === 'unknown';
export function deadline(c: ChargebackSummary, asOf?: string): string {
  if (!c.due_on) return 'The imported records state no deadline.';
  const d = day(c.due_on, asOf);
  if (!open(c)) return `The reply was due ${d}.`;
  const n = c.days_left ?? 0;
  if (n < 0) return `Reply was due ${d}, ${plural(-n, 'day')} ago.`;
  return `Reply by ${d}, ${n === 0 ? 'today' : `${plural(n, 'day')} left`}.`;
}

/** Record text for reading: no processor identifiers, dates as words. File names are left alone. */
export const readable = (text: string) =>
  /\.\w{3,4}$/.test(text)
    ? text
    : text.replace(/\s*\b(?:ch|po|dp|txn|py|re)_\w+/g, '').replace(/\b\d{4}-\d{2}-\d{2}\b/g, (d) => day(d));
