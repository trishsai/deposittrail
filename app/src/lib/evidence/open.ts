import type { Component } from 'svelte';
import type { Drill, RecordRef, RefKind } from '../api/types';
import { openLayer } from '../stage/layers.svelte';
import { problem } from '../state/toast.svelte';

/** Which sheet shows which record. Each workspace adds its own lines here; anything not listed
 *  opens as its source rows. A sheet receives `{ ref, close }`. */
const sheets: Partial<Record<RefKind, () => Promise<{ default: Component<any> }>>> = {
  payout: () => import('../../sections/moneyin/Trail.svelte'),
  match_group: () => import('../../sections/moneyin/Trail.svelte'),
  bank_transaction: () => import('../../sections/moneyin/Trail.svelte'),
  sale: () => import('../../sections/moneyin/Trail.svelte'),
};

/** Open a record from the element that represents it. */
export async function openRef(from: HTMLElement | null, ref: RecordRef, label: string) {
  const load = sheets[ref.kind];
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
