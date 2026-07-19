<script lang="ts">
  // The last twelve charges as small bars from zero, so a step in price shows.
  let { values, label }: { values: number[]; label: string } = $props();
  const last = $derived(values.slice(-12));
  const max = $derived(Math.max(...last, 1));
</script>

<svg viewBox="0 0 59 30" width="59" height="30" role="img" aria-label={label}>
  {#each last as v, i}
    {const h = $derived(Math.max(2, (v / max) * 30))}
    <rect
      x={(12 - last.length + i) * 5}
      y={30 - h}
      width="3"
      height={h}
      rx="1"
      fill={v > (last[0] ?? v) ? 'var(--bar-on)' : 'var(--bar)'}
    />
  {/each}
</svg>
