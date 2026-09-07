<script lang="ts">
  // Opens a file where a figure points: at the region of a page, or at a row.
  import { call } from '../api/client';
  import type { ImportBatch, RecordRef, SourceRef } from '../api/types';
  import { app } from '../state/app.svelte';
  import { isPdfName } from './labels';
  import PdfSheet from './PdfSheet.svelte';
  import ReviewSheet from './ReviewSheet.svelte';

  let { source, ref }: { source?: SourceRef; ref?: RecordRef } = $props();

  let found = $state.raw<{ batch: ImportBatch; row?: number } | null>(null),
    error = $state('');

  async function find(business: number) {
    const all = await call('import_list', { business_id: business });
    // Newest first, so a file imported again is opened as it stands now.
    const of = (file: number) =>
      all.find((b) => b.file_id === file && b.status === 'committed') ?? all.find((b) => b.file_id === file);
    if (source) {
      const batch = of(source.file_id);
      return batch && { batch, row: source.source_row_id };
    }
    if (ref?.kind === 'source_file') {
      const batch = of(ref.id);
      return batch && { batch };
    }
    if (ref?.kind === 'import_batch') {
      const batch = all.find((b) => b.batch_id === ref.id);
      return batch && { batch };
    }
    if (ref?.kind !== 'source_row') return undefined;
    const r = await call('import_row_get', { business_id: business, source_row_id: ref.id });
    return { batch: r.batch, row: ref.id };
  }
  $effect(() => {
    const id = app.business?.id;
    if (!id) return;
    void find(id)
      .then((r) => (r ? (found = r) : (error = 'That file is no longer in your records.')))
      .catch((e) => (error = e.message ?? String(e)));
  });
</script>

{#if found}
  {#if isPdfName(found.batch.file_name)}
    <PdfSheet
      file={found.batch.file_id}
      name={found.batch.file_name}
      page={source?.page ?? 1}
      region={source?.region}
    />
  {:else}
    <ReviewSheet batch={found.batch.batch_id} focus={found.row} />
  {/if}
{:else}
  <p role={error ? 'alert' : 'status'}>{error || 'Finding the file.'}</p>
{/if}

<style>
  p {
    padding: 40px;
    color: var(--ink-2);
  }
</style>
