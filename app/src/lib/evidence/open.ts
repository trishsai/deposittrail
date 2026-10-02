import type { Component } from 'svelte';
import type { Drill, RecordRef, RefKind } from '../api/types';
import { ApiError, call } from '../api/client';
import { closeLayer, layers, openLayer } from '../stage/layers.svelte';
import { goto } from '../stage/navigate.svelte';
import { app } from '../state/app.svelte';
import { problem } from '../state/toast.svelte';

/** Which sheet shows which record. Each workspace adds its own lines here; anything not listed
 *  opens as its source rows. A sheet receives `{ ref, close }`. */
const sheets: Partial<Record<RefKind, () => Promise<{ default: Component<any> }>>> = {
  payout: () => import('../../sections/moneyin/Trail.svelte'),
  match_group: () => import('../../sections/moneyin/Trail.svelte'),
  bank_transaction: () => import('../../sections/moneyin/Trail.svelte'),
  sale: () => import('../../sections/moneyin/Trail.svelte'),
  source_file: () => import('../files/SourceSheet.svelte'),
  source_row: () => import('../files/SourceSheet.svelte'),
  import_batch: () => import('../files/SourceSheet.svelte'),
  exception: () => import('../../sections/moneyin/ExceptionSheet.svelte'),
  match_rule: () => import('../../sections/moneyin/RulesSheet.svelte'),
  investigation: () => import('../investigate/InvestigateSheet.svelte'),
  invoice: () => import('../../sections/receivables/InvoiceSheet.svelte'),
  customer: () => import('../../sections/receivables/CustomerSheet.svelte'),
  vendor_bill: () => import('../../sections/moneyout/BillSheet.svelte'),
  chargeback: () => import('../../sections/disputes/CaseSheet.svelte'),
  recurring_series: () => import('../../sections/subscriptions/SeriesSheet.svelte'),
};

/** A bank line that took money out has no money trail; it opens as its own row. */
async function traceable(ref: RecordRef) {
  if (ref.kind !== 'bank_transaction' || !app.business) return true;
  return call('route_get', { business_id: app.business.id, ref }).then(
    () => true,
    (e) => !(e instanceof ApiError && e.code === 'invalid_args'),
  );
}

/** Open a record from the element that represents it. */
export async function openRef(from: HTMLElement | null, ref: RecordRef, label: string) {
  // A processor is not a row with a source line: what there is to see about it is its Fee X-ray.
  if (ref.kind === 'processor') {
    for (const l of layers.list) closeLayer(l.id);
    return goto('fees', { processor_id: ref.id });
  }
  const load = (await traceable(ref)) ? sheets[ref.kind] : undefined;
  if (!load) return openDrill(from, { op: 'rows_query', args: { query: { set: 'records', refs: [ref] } } }, label);
  try {
    openLayer(from, (await load()).default, { ref }, label);
  } catch (e) {
    problem(e);
  }
}
/** Open the exact rows behind a figure. */
export async function openDrill(from: HTMLElement | null, drill: Drill, label: string) {
  try {
    openLayer(from, (await import('./RowsSheet.svelte')).default as Component<any>, { drill, label }, label);
  } catch (e) {
    problem(e);
  }
}
/** The element a click came from, or the nearest surface around it. */
export const surface = (e: Event, selector?: string) => {
  const el = e.currentTarget as HTMLElement;
  return selector ? (el.closest<HTMLElement>(selector) ?? el) : el;
};
