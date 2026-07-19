<script lang="ts">
  // Source references as doors: each one asks for its file at that row.
  import type { SourceRef } from '../api/types';
  import { openRef } from '../evidence/open';
  import { count } from '../format';
  let { sources, max = 2 }: { sources: SourceRef[]; max?: number } = $props();
  const files = $derived.by(() => {
    const by = new Map<number, { first: SourceRef; n: number }>();
    for (const s of sources) {
      const f = by.get(s.file_id);
      if (!f) by.set(s.file_id, { first: s, n: 1 });
      else f.n++;
    }
    return [...by.values()];
  });
  const text = (f: { first: SourceRef; n: number }) =>
    f.first.page != null
      ? `${f.first.file_name}, page ${f.first.page}`
      : f.n === 1
        ? `${f.first.file_name}, row ${count(f.first.row_number)}`
        : `${f.first.file_name}, ${count(f.n)} rows`;
</script>

<span class="src">
  {#each files.slice(0, max) as f (f.first.file_id)}<button
      type="button"
      onclick={(e) => openRef(e.currentTarget, { kind: 'source_row', id: f.first.source_row_id }, f.first.file_name)}
    >
      {text(f)}
    </button>{/each}
  {#if files.length > max}<span>and {files.length - max} more files</span>{/if}
</span>

<style>
  .src {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 2px 10px;
    color: var(--ink-3);
    font-size: var(--t-micro);
    min-width: 0;
  }
  button {
    color: inherit;
    text-align: left;
    overflow-wrap: anywhere;
    text-decoration: underline;
    text-decoration-color: var(--ink-faint);
    text-underline-offset: 3px;
  }
</style>
