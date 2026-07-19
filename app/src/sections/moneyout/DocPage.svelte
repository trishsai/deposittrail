<script lang="ts">
  // The page a value was read from, with the fields found on it marked.
  import { fileUrl } from '../../lib/api/client';
  import type { PdfField } from '../../lib/api/types';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  let {
    fileId,
    page = 1,
    fields = [],
    name = 'Source document',
  }: { fileId: number; page?: number; fields?: PdfField[]; name?: string } = $props();
  const q = query('pdf_page', () => ({ business_id: app.business!.id, file_id: fileId, page }));
</script>

{#if q.data}
  <figure style:aspect-ratio="{q.data.width} / {q.data.height}">
    <img src={fileUrl(q.data.image_path)} alt="Page {page} of {name}" />
    {#each fields.filter((f) => f.region && f.page === page) as f (f.id)}<i
        title="{f.label}: {f.value}"
        style:left="{(f.region!.x / q.data.width) * 100}%"
        style:top="{(f.region!.y / q.data.height) * 100}%"
        style:width="{(f.region!.width / q.data.width) * 100}%"
        style:height="{(f.region!.height / q.data.height) * 100}%"
      ></i>{/each}
  </figure>
{:else if q.error}<p>The page image is not available: {q.error.message}</p>{/if}

<style>
  figure {
    position: relative;
    margin: 0;
    width: 100%;
    border-radius: 16px;
    overflow: hidden;
    background: #fff;
    box-shadow: var(--sh-card);
    flex: none;
  }
  img {
    width: 100%;
    height: 100%;
    display: block;
  }
  i {
    position: absolute;
    border-radius: 3px;
    background: rgba(226, 190, 90, 0.22);
    outline: 1px solid rgba(125, 90, 16, 0.55);
  }
  p {
    font-size: var(--t-label);
    color: var(--ink-3);
  }
</style>
