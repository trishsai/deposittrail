<script lang="ts">
  import { fade } from 'svelte/transition';
  // Fine-lined bars. The baseline and axis never move; only heights change.
  interface B {
    id: string;
    label: string;
    value: number;
    display: string;
    current?: boolean;
  }
  let {
    data,
    selected,
    tint,
    format,
    onselect,
  }: {
    data: B[];
    selected?: string;
    tint?: string;
    format: (n: number) => string;
    onselect?: (b: B, el: HTMLElement) => void;
  } = $props();
  // Round gridlines: the smallest 1, 2, 2.5 or 5 step that needs five or fewer rows.
  const scale = (n: number) => {
    const p = 10 ** Math.floor(Math.log10(n / 5 || 1));
    const st = [1, 2, 2.5, 5, 10].map((m) => m * p).find((x) => n / x <= 5) ?? n / 5;
    return { st, rows: Math.max(1, Math.ceil(n / st)) };
  };
  const sc = $derived(scale(Math.max(...data.map((d) => d.value), 1)));
  const max = $derived(sc.st * sc.rows);
  const lines = $derived(data.length > 9 ? 6 : data.length > 5 ? 9 : 16);
  let shown = $state(false),
    hover = $state<string | null>(null);
  $effect(() => {
    requestAnimationFrame(() => requestAnimationFrame(() => (shown = true)));
  });
  const active = $derived(hover ?? selected ?? data.find((d) => d.current)?.id);
</script>

<div class="fb" style:--n={data.length} style:--t={tint ?? 'var(--bar-on)'}>
  <div class="grid" aria-hidden="true">
    {#each { length: sc.rows + 1 } as _, g}<div class="gl" style:bottom="{(g / sc.rows) * 100}%">
        <span class="num">{format(sc.st * g)}</span>
      </div>{/each}
  </div>
  <div class="cols">
    {#each data as d, i (i)}
      <button
        class={['col', d.id === active && 'on']}
        style:--i={i}
        aria-label="{d.label}: {d.display}. Open records"
        onclick={(e) => onselect?.(d, e.currentTarget)}
        onpointerenter={() => (hover = d.id)}
        onpointerleave={() => (hover = null)}
        onfocus={() => (hover = d.id)}
        onblur={() => (hover = null)}
      >
        <div class="bars" aria-hidden="true">
          {#each { length: lines } as _, k}<i
              style:transform="scaleY({shown ? Math.max(0.004, d.value / max) : 0})"
              style:transition-delay="{shown ? i * 34 + k * 9 : 0}ms"
            ></i>{/each}
        </div>
        {#if d.id === active}<div
            class="tip num"
            in:fade={{ duration: 120 }}
            style:bottom="calc({(d.value / max) * 100}% + 8px)"
          >
            {d.display}
          </div>{/if}
        <span class="lb">{d.label}</span>
      </button>
    {/each}
  </div>
</div>

<style>
  .fb {
    position: relative;
    height: 100%;
    padding: 0 0 26px 44px;
  }
  .grid {
    position: absolute;
    inset: 0 0 26px 0;
  }
  .gl {
    position: absolute;
    left: 44px;
    right: 0;
    height: 1px;
    background: repeating-linear-gradient(90deg, var(--grid) 0 2px, transparent 2px 6px);
  }
  .gl span {
    position: absolute;
    right: calc(100% + 8px);
    top: -8px;
    font-size: var(--t-micro);
    line-height: 16px;
    color: var(--ink-3);
    white-space: nowrap;
  }
  .cols {
    position: relative;
    height: 100%;
    display: grid;
    grid-template-columns: repeat(var(--n), 1fr);
    gap: clamp(4px, 1.6%, 10px);
  }
  .col {
    position: relative;
    height: 100%;
    min-width: 0;
    border-radius: 8px;
  }
  .bars {
    position: absolute;
    inset: 0;
    display: flex;
    justify-content: space-between;
  }
  .bars i {
    width: 1.6px;
    height: 100%;
    background: var(--bar);
    transform-origin: 50% 100%;
    transition:
      transform 620ms var(--arrive),
      background-color var(--d-quick) ease;
  }
  .col.on .bars i {
    background: var(--t);
  }
  .lb {
    position: absolute;
    top: calc(100% + 8px);
    left: 50%;
    transform: translateX(-50%);
    font-size: var(--t-micro);
    color: var(--ink-3);
    white-space: nowrap;
  }
  .col.on .lb {
    color: var(--ink);
    font-weight: 600;
  }
  .tip {
    position: absolute;
    left: 50%;
    transform: translateX(-50%);
    background: var(--graphite);
    color: var(--on-graphite);
    font-size: var(--t-micro);
    font-weight: 600;
    line-height: 22px;
    padding: 0 9px;
    border-radius: 99px;
    white-space: nowrap;
    pointer-events: none;
    z-index: 3;
  }
  .col:last-child .tip {
    left: auto;
    right: -6px;
    transform: none;
  }
  .col:first-child .tip {
    left: -6px;
    transform: none;
  }
</style>
