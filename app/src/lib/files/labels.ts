// Words for file kinds, row outcomes and confidence, shared by every file surface.
import type { ImportCounts, RowOutcome, SourceKind } from '../api/types';

export const kinds: Record<SourceKind, string> = {
  bank_csv: 'Bank statement',
  card_csv: 'Card statement',
  square_transactions: 'Square sales',
  square_transfers: 'Square transfers',
  square_items: 'Square item sales',
  stripe_balance: 'Stripe balance',
  stripe_payouts: 'Stripe payouts',
  stripe_refunds: 'Stripe refunds',
  stripe_disputes: 'Stripe disputes',
  stripe_payments: 'Stripe payments',
  invoices: 'Customer invoices',
  customer_payments: 'Customer payments',
  vendor_bills: 'Vendor bills',
  vendor_bill_lines: 'Vendor bill lines',
  vendor_credits: 'Vendor credits',
  purchase_orders: 'Purchase orders',
  receiving: 'Receiving records',
  products: 'Product list',
  inventory: 'Inventory count',
  recipes: 'Recipe file',
  pdf_invoice: 'Invoice or bill PDF',
  pdf_statement: 'Processor statement PDF',
  pdf_contract: 'Processor contract PDF',
  generic: 'Other sales export',
  unknown: 'Not recognized',
};

export const isPdfKind = (k: SourceKind) => k.startsWith('pdf_');
export const isPdfName = (name: string) => name.toLowerCase().endsWith('.pdf');

export const outcomes: Record<RowOutcome, { label: string; tone: string; icon: string }> = {
  accepted: { label: 'Accepted', tone: 'ok', icon: 'check' },
  needs_review: { label: 'Needs review', tone: 'unsure', icon: 'gap' },
  rejected: { label: 'Rejected', tone: 'late', icon: 'x' },
  duplicate: { label: 'Duplicate', tone: 'wait', icon: 'repeat' },
  skipped: { label: 'Left out', tone: 'wait', icon: 'back' },
};
export const countOrder = ['accepted', 'needs_review', 'rejected', 'duplicate'] as const;
export const countOf = (c: ImportCounts, o: RowOutcome) => c[o];

/** Confidence is a reading of the headings and values, said in words. */
export function sureness(ppm: number): string {
  if (ppm >= 950_000) return 'Certain';
  if (ppm >= 850_000) return 'Very likely';
  if (ppm >= 600_000) return 'Probably';
  if (ppm > 0) return 'A guess';
  return 'Not found';
}

/** Cut a long string between words, never inside one. */
export function clip(text: string, max: number): string {
  if (text.length <= max) return text;
  const cut = text.slice(0, max + 1);
  const at = Math.max(cut.lastIndexOf(' '), cut.lastIndexOf('_'), cut.lastIndexOf('-'), cut.lastIndexOf(','));
  return (at > max * 0.4 ? cut.slice(0, at) : text.split(/[\s_,-]/)[0]!) + '…';
}
/** Let a long file name wrap at its separators. */
export const breakable = (name: string) => name.replace(/([_\-.])/g, '$1\u200b');

/** A template's field id in words: `posted_on` is the date, `batch_id` is the batch ID. */
export const fieldName = (id: string) => {
  if (id === 'posted_on') return 'Date';
  const words = id.replace(/_/g, ' ').replace(/\bid\b/g, 'ID');
  return words.charAt(0).toUpperCase() + words.slice(1);
};
