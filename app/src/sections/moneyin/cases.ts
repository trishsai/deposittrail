// Words for review items: how urgent, what kind, and what an owner can do about it.
import type { ExceptionKind, ExceptionSummary, Severity } from '../../lib/api/types';

export const severity: Record<Severity, { label: string; tone: 'gold' | 'mist' | 'graphite' }> = {
  urgent: { label: 'Urgent', tone: 'gold' },
  soon: { label: 'Soon', tone: 'mist' },
  watch: { label: 'Keep an eye on', tone: 'graphite' },
};

interface KindLook {
  label: string;
  icon: string;
  todo: string;
  /** Workspace where the work happens, when it is not here. */
  go?: [string, string];
}
export const kinds: Record<ExceptionKind, KindLook> = {
  missing_deposit: {
    label: 'Payout not in the bank',
    icon: 'gap',
    todo: 'Check the processor dashboard for a hold or a bank rejection, then import a newer bank export.',
  },
  delayed_payout: {
    label: 'Payout running late',
    icon: 'clock',
    todo: 'Give it a business day, then import a newer bank export. If it is still missing, ask the processor.',
  },
  unmatched_transfer: {
    label: 'Deposit without a match',
    icon: 'moneyin',
    todo: 'Open the money trail, then confirm a suggestion or link the records by hand.',
  },
  unexplained_difference: {
    label: 'Amounts do not agree',
    icon: 'gap',
    todo: 'Open the money trail and look at each line. Name the difference when you can explain it.',
  },
  duplicate_deposit: {
    label: 'Possible double deposit',
    icon: 'repeat',
    todo: 'Compare both bank lines. If one is a repeat, ask your bank to correct it.',
  },
  unaccounted_refund: {
    label: 'Refund not accounted for',
    icon: 'moneyin',
    todo: 'Find the refund in the processor export and check which payout took it.',
  },
  unusual_chargeback: {
    label: 'Unusual dispute',
    icon: 'dispute',
    todo: 'Open the dispute case and gather the evidence.',
    go: ['disp', 'Open Disputes'],
  },
  processor_bank_mismatch: {
    label: 'Processor and bank disagree',
    icon: 'gap',
    todo: 'Compare the payout with the bank line and ask the processor about the difference.',
  },
  duplicate_bill: {
    label: 'Bill entered twice',
    icon: 'invoice',
    todo: 'Compare both copies before paying. Keep one.',
    go: ['out', 'Open Money out'],
  },
  duplicate_charge: {
    label: 'Charged or paid twice',
    icon: 'repeat',
    todo: 'Ask the supplier for a refund or a credit for the second payment.',
    go: ['out', 'Open Money out'],
  },
  missing_credit: {
    label: 'Credit not applied',
    icon: 'invoice',
    todo: 'Ask the supplier to apply the credit to the next bill.',
    go: ['out', 'Open Money out'],
  },
  price_increase: {
    label: 'Price went up',
    icon: 'flour',
    todo: 'Check the delivery note and pack size, then ask the supplier or get a second quote.',
    go: ['out', 'Open Money out'],
  },
  new_fee: {
    label: 'New processor fee',
    icon: 'fees',
    todo: 'Ask the processor what the fee is for and whether it can be removed.',
    go: ['fees', 'Open Fee X-ray'],
  },
  fee_increase: {
    label: 'Fee went up',
    icon: 'fees',
    todo: 'Compare the rate with your contract and ask the processor to explain it.',
    go: ['fees', 'Open Fee X-ray'],
  },
  overdue_invoice: {
    label: 'Invoice overdue',
    icon: 'clock',
    todo: 'Prepare a reminder for this customer and record a promise to pay if they give one.',
    go: ['recv', 'Open Receivables'],
  },
  broken_promise: {
    label: 'Promise not kept',
    icon: 'clock',
    todo: 'Follow up with the customer and agree a new date.',
    go: ['recv', 'Open Receivables'],
  },
  bill_due: {
    label: 'Bill coming due',
    icon: 'calendar',
    todo: 'Check the bill and approve it before the due date.',
    go: ['out', 'Open Money out'],
  },
  subscription_increase: {
    label: 'Subscription went up',
    icon: 'repeat',
    todo: 'Decide whether you still need it, and mark it in Subscriptions.',
    go: ['subs', 'Open Subscriptions'],
  },
  chargeback_deadline: {
    label: 'Dispute deadline',
    icon: 'dispute',
    todo: 'Complete the evidence packet before the deadline.',
    go: ['disp', 'Open Disputes'],
  },
  three_way_mismatch: {
    label: 'Order, delivery and bill disagree',
    icon: 'invoice',
    todo: 'Compare the purchase order, the receiving record and the bill before paying.',
    go: ['out', 'Open Money out'],
  },
  collision_week: {
    label: 'Tight week',
    icon: 'calendar',
    todo: 'Look at what falls due that week and what money is expected before it.',
    go: ['cash', 'Open the cash calendar'],
  },
  needs_review: {
    label: 'Imported rows need a look',
    icon: 'records',
    todo: 'Open the import and confirm or correct the rows that could not be read for certain.',
    go: ['records', 'Open Records'],
  },
};
export const moneyInKinds: ExceptionKind[] = [
  'missing_deposit',
  'delayed_payout',
  'unmatched_transfer',
  'unexplained_difference',
  'duplicate_deposit',
  'processor_bank_mismatch',
  'unaccounted_refund',
];
export const keyOf = (e: ExceptionSummary) => `${e.kind}:${e.id}`;
