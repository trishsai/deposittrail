<script lang="ts">
  // One attached document, page by page.
  import { call, fileUrl } from '../../lib/api/client';
  import type { PdfPage } from '../../lib/api/types';
  import { openRef, surface } from '../../lib/evidence/open';
  import { app } from '../../lib/state/app.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';

  let { fileId, title }: { fileId: number; title: string } = $props();
  let n = $state(1),
    page = $state.raw<PdfPage | null>(null),
    failed = $state('');
  $effect(() => {
    const business_id = app.business?.id,
      number = n;
    if (!business_id) return;
    call('pdf_page', { business_id, file_id: fileId, page: number })
      .then((p) => ((page = p), (failed = '')))
      .catch((e) => (failed = e instanceof Error ? e.message : String(e)));
  });
</script>

<SheetFrame
  size="medium"
  ready={!!page || !!failed}
  {title}
  sub={page && page.page_count > 1 ? `Page ${page.page} of ${page.page_count}` : ''}
>
  {#if failed}
    <p>This file has no page preview.</p>
    <p class="note">{failed}</p>
  {:else if page}
    <img src={fileUrl(page.image_path)} alt="{title}, page {page.page}" width={page.width} height={page.height} />
  {/if}
  {#snippet footer()}
    {#if page && page.page_count > 1}
      <Button disabled={n <= 1} onclick={() => n--}>Previous page</Button>
      <Button disabled={n >= page.page_count} onclick={() => n++}>Next page</Button>
    {/if}
    <Button onclick={(e) => openRef(surface(e), { kind: 'source_file', id: fileId }, title)}>Show file details</Button>
  {/snippet}
</SheetFrame>

<style>
  img {
    display: block;
    width: min(100%, 640px);
    height: auto;
    margin: 0 auto;
    background: #fff;
    border-radius: 12px;
    box-shadow: var(--sh-card);
  }
</style>
