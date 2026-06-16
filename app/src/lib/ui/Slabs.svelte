<script lang="ts">
  // The fee rate, taken apart. Slab thickness is each fee's share of cost; the chosen slab slides out.
  interface Slab {
    id: string;
    name: string;
    figure: string;
    share: number;
    per100: string;
    fresh?: boolean;
  }
  let {
    slabs,
    sel = $bindable(0),
    width,
    height,
    onopen,
  }: {
    slabs: Slab[];
    sel?: number;
    width: number;
    height: number;
    onopen?: (s: Slab, el: HTMLElement) => void;
  } = $props();
  const W = $derived(Math.min(430, width * 0.5)),
    avail = $derived(height - 214),
    min = 34;
  const total = $derived(slabs.reduce((n, s) => n + s.share, 0));
  const hs = $derived(slabs.map((s) => min + (avail - min * slabs.length) * (s.share / (total || 1))));
  const ys = $derived(hs.map((_, i) => hs.slice(0, i).reduce((a, b) => a + b, 0)));
  let els: HTMLElement[] = $state([]),
    entered = $state(false);
  $effect(() => {
    const t = setTimeout(() => (entered = true), 60);
    return () => clearTimeout(t);
  });
  const key = (e: KeyboardEvent) => {
    const d = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    sel = Math.max(0, Math.min(slabs.length - 1, sel + d));
    els[sel]?.focus();
  };
</script>

<div
  class="stack"
  role="toolbar"
  tabindex="-1"
  aria-orientation="vertical"
  aria-label="What the rate is made of"
  onkeydown={key}
  style:width="{W}px"
  style:height="{avail}px"
>
  {#each slabs as s, i (s.id)}<button
      bind:this={els[i]}
      class={['slab', i === sel && 'on']}
      aria-pressed={i === sel}
      tabindex={i === sel ? 0 : -1}
      aria-label="{s.name}, {s.figure}, {s.per100} of every $100"
      style:height="{(hs[i] ?? 0) + 26}px"
      style:top="{ys[i]}px"
      style:z-index={i + 1}
      style:--dy="{entered ? 0 : 160 + i * 20}px"
      style:transition-delay="{entered ? (slabs.length - i) * 25 : 0}ms"
      onclick={() => (i === sel ? onopen?.(s, els[i]!) : (sel = i))}
    >
      <span class={['mat', ['m-row-gold', 'm-row-mist', 'm-wide-iris', 'm-row-gold'][i % 4]]}></span><span class="n">
        {s.name}{#if s.fresh}<i>New</i>{/if}
      </span><b class="num">{s.per100}</b>
    </button>{/each}
</div>

<style>
  .stack {
    position: absolute;
    right: 34px;
    bottom: 0;
  }
  .slab {
    position: absolute;
    left: 0;
    right: 0;
    border-radius: 22px;
    padding: 0 20px;
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    color: #1a1a1b;
    box-shadow: 0 -6px 18px -8px rgba(50, 50, 70, 0.32);
    transform: translate3d(0, var(--dy), 0);
    transition: transform var(--d-open) var(--drawer);
  }
  .slab.on {
    transform: translate3d(-34px, var(--dy), 0);
  }
  .mat {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    z-index: -1;
    box-shadow:
      inset 0 1px 0 #fff,
      inset 0 0 0 1px rgba(255, 255, 255, 0.4);
  }
  .slab {
    isolation: isolate;
  }
  .n {
    font: 360 0.9375rem/30px var(--serif);
  }
  .n i {
    font: 600 11.5px/18px var(--sans);
    margin-left: 8px;
    padding: 0 8px;
    border-radius: 9px;
    background: var(--st-unsure-bg);
    color: var(--st-unsure);
    display: inline-block;
  }
  b {
    font-size: 0.9375rem;
    font-weight: 600;
    line-height: 30px;
    letter-spacing: -0.02em;
  }
  @media (hover: hover) {
    .slab:not(.on):hover {
      transform: translate3d(-10px, var(--dy), 0);
    }
  }
</style>
