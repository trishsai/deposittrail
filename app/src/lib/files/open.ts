import type { SourceRef } from '../api/types';
import { openLayer } from '../stage/layers.svelte';
import { problem } from '../state/toast.svelte';

/** Open the file behind a figure at its row or page region, growing from `from`. */
export async function openSource(from: HTMLElement | null, source: SourceRef) {
  try {
    const sheet = (await import('./SourceSheet.svelte')).default;
    openLayer(from, sheet, { source }, `${source.file_name}, row ${source.row_number}`);
  } catch (e) {
    problem(e);
  }
}
