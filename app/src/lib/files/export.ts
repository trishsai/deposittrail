import { call, isTauri, pickSavePath } from '../api/client';
import type { RowSet, RowSort } from '../api/types';
import { count } from '../format';
import { app } from '../state/app.svelte';
import { problem, say } from '../state/toast.svelte';

/** Save the rows on show as a CSV file, from the records themselves and not from the screen. */
export async function saveRows(name: string, query: RowSet, o: { sort?: RowSort; search?: string } = {}) {
  try {
    const dest_path = isTauri ? await pickSavePath(`${name}.csv`) : null;
    if (isTauri && !dest_path) return;
    const r = await call('rows_export', { business_id: app.business!.id, query, dest_path, ...o });
    say(`${count(r.rows ?? 0)} ${r.rows === 1 ? 'row' : 'rows'} saved as ${r.file_name}.`);
  } catch (e) {
    problem(e);
  }
}
/** `Cash in, Dec 14 – 20` as a file name: `cash-in-dec-14-20`. */
export const fileStem = (title: string) =>
  title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-|-$/g, '') || 'rows';
