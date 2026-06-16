<script lang="ts">
  // "square-transactions-dec.csv, rows 11,204 to 11,267". The original file is always named.
  import type { SourceRef } from '../api/types';
  import { count } from '../format';
  let { sources, max = 2 }: { sources: SourceRef[]; max?: number } = $props();
  const files = $derived.by(() => {
    const by = new Map<number, { name: string; rows: number[]; page: number | null }>();
    for (const s of sources) {
      const f = by.get(s.file_id) ?? { name: s.file_name, rows: [], page: s.page };
      f.rows.push(s.row_number);
      by.set(s.file_id, f);
    }
    return [...by.values()].map((f) => {
      const r = f.rows.sort((a, b) => a - b),
        a = r[0] ?? 0,
        b = r.at(-1) ?? a;
      if (f.page != null) return `${f.name}, page ${f.page}`;
      if (a === b) return `${f.name}, row ${count(a)}`;
      return b - a === r.length - 1
        ? `${f.name}, rows ${count(a)} to ${count(b)}`
        : `${f.name}, ${count(r.length)} rows`;
    });
  });
</script>

<span class="src">
  {files.slice(0, max).join('; ')}{files.length > max ? ` and ${files.length - max} more files` : ''}
</span>

<style>
  .src {
    color: var(--ink-3);
    font-size: var(--t-label);
    user-select: text;
    -webkit-user-select: text;
  }
</style>
