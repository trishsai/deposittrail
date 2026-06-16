<script lang="ts">
  let { values, on = [], kind = 'line' }: { values: number[]; on?: number[]; kind?: 'line' | 'dot' } = $props();
  const max = $derived(Math.max(...values, 1));
  const bars = $derived(values.map((v, i) => ({ h: Math.max(3, (v / max) * 32), act: on.includes(i) })));
</script>

<svg class="m" viewBox="0 0 {values.length * 5} 34" preserveAspectRatio="xMaxYMax meet" aria-hidden="true">
  {#each bars as { h, act }, i}
    {#if kind === 'dot'}{#each { length: Math.max(1, Math.round(h / 4.6)) } as _, k}<rect
          x={i * 5 + 1}
          y={32 - k * 4.6 - 2}
          width="2.5"
          height="2.5"
          rx=".6"
          fill={act ? 'var(--bar-on)' : 'var(--bar)'}
          opacity={act ? 1 : 0.85}
        />{/each}
    {:else}<rect
        x={i * 5 + 1.4}
        y={34 - h}
        width="1.9"
        height={h}
        rx=".5"
        fill={act ? 'var(--bar-on)' : 'var(--bar)'}
      />{/if}{/each}
</svg>

<style>
  .m {
    height: 34px;
    width: auto;
    max-width: 58px;
    display: block;
  }
</style>
