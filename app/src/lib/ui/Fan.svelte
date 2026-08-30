<script lang="ts">
  // Generic standing cards for aging, categories, packets. Height follows value when `scale` is set.
  import Icon from './Icon.svelte';
  interface Item {
    id: string;
    title: string;
    sub?: string;
    figure: string;
    note?: string;
    icon?: string;
    color?: string;
    mat?: string;
    share?: number;
    missing?: boolean;
  }
  let {
    items,
    focus = $bindable(0),
    width,
    height,
    top = 252,
    flank = 40,
    onopen,
    label,
  }: {
    items: Item[];
    focus?: number;
    width: number;
    height: number;
    top?: number;
    flank?: number;
    onopen?: (i: Item, el: HTMLElement) => void;
    label: string;
  } = $props();
  const LAP = $derived(items.length > 5 ? 0.56 : 0.67);
  const gaps = $derived(items.slice(1).map((it, i) => (it.missing || items[i]!.missing ? 1.05 : LAP)));
  const cw = $derived(
    Math.max(104, Math.min(Math.max(204, width * 0.18), (width - flank * 2) / (1 + gaps.reduce((a, b) => a + b, 0)))),
  );
  const xs = $derived.by(() => {
    const x = [0];
    gaps.forEach((g, i) => x.push(x[i]! + g * cw));
    const m = x[x.length - 1]! / 2;
    return x.map((v) => v - m);
  });
  const vis = $derived(Math.min(cw * 1.12, height - top));
  const mx = $derived(Math.max(...items.map((i) => i.share ?? 0), 0.0001));
  const y = (it: Item, d: number) =>
    it.share == null
      ? [0, vis * 0.15, vis * 0.25, vis * 0.32, vis * 0.37, vis * 0.4][Math.min(d, 5)]
      : (d === 0 ? 0 : 1) * vis * 0.1 + vis * 0.36 * (1 - it.share / mx);
  let els: HTMLElement[] = $state([]),
    entered = $state(false);
  $effect(() => {
    const t = setTimeout(() => (entered = true), 60);
    return () => clearTimeout(t);
  });
  const key = (e: KeyboardEvent) => {
    const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    focus = Math.max(0, Math.min(items.length - 1, focus + d));
    els[focus]?.focus();
  };
</script>

<div
  class="fan"
  role="toolbar"
  tabindex="-1"
  aria-label={label}
  onkeydown={key}
  style:--cw="{cw}px"
  style:--hide="{cw * (1 - LAP) + 12}px"
  style:--h="{vis + 40}px"
>
  {#each items as it, i (it.id)}<button
      bind:this={els[i]}
      class={[
        'card stand',
        i === focus && 'front',
        it.missing && 'void',
        i > focus && !it.missing && !items[i - 1]?.missing && 'right',
      ]}
      tabindex={i === focus ? 0 : -1}
      aria-pressed={i === focus}
      aria-label="{it.title}: {it.figure}. {it.note ?? ''}"
      style:--c={it.color}
      style:z-index={20 - Math.abs(i - focus)}
      style:--x="{xs[i]}px"
      style:--y="{entered ? y(it, Math.abs(i - focus)) : vis + 40}px"
      style:--sc={i === focus ? 1 : 0.96}
      onclick={() => (i === focus ? onopen?.(it, els[i]!) : (focus = i))}
    >
      <span class={['mat', it.mat ?? 'dyed']}></span><span class="hd">
        {it.title} <em>{it.sub ?? ''}</em>
      </span>{#if it.icon}<span class="ic"><Icon name={it.icon} size={19} /></span>{/if}<span class="bd">
        <b class="num">{it.figure}</b><small>{it.note ?? ''}</small>
      </span>
    </button>{/each}
</div>

<style>
  .fan {
    position: absolute;
    inset: 0;
    /* clip, not hidden: focusing a card must not scroll the fan up into the headline */
    overflow: clip;
  }
  .card {
    position: absolute;
    left: 50%;
    bottom: -40px;
    width: var(--cw);
    height: var(--h);
    margin-left: calc(var(--cw) / -2);
    border-radius: 26px;
    box-shadow: var(--sh-card);
    transform: translate3d(var(--x), var(--y), 0) scale(var(--sc));
    transform-origin: 50% 100%;
    transition: transform var(--d-open) var(--drawer);
    color: var(--on-mat);
  }
  .mat {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.95),
      inset 0 0 0 1px rgba(255, 255, 255, 0.35);
  }
  .dyed {
    background:
      radial-gradient(circle at 128% 122%, transparent 50%, rgba(255, 255, 255, 0.5) 55%, transparent 62%),
      radial-gradient(70% 46% at 40% 2%, rgba(255, 255, 255, 0.7), transparent 80%),
      linear-gradient(155deg, color-mix(in oklab, var(--c) 20%, #fbfbfc), color-mix(in oklab, var(--c) 52%, #ecebec));
  }
  .hd {
    position: absolute;
    left: 16px;
    top: 15px;
    right: 12px;
    font: 360 var(--t-lead)/1.2 var(--serif);
    white-space: nowrap;
    overflow: hidden;
  }
  .hd em {
    font-style: normal;
    opacity: 0.55;
  }
  .ic {
    position: absolute;
    right: 14px;
    top: 14px;
    opacity: 0;
    transition: opacity var(--d-quick) ease;
  }
  .front .ic {
    opacity: 0.85;
  }
  .bd {
    position: absolute;
    left: 16px;
    right: 10px;
    top: 42px;
    transition: opacity var(--d-quick) ease;
  }
  .bd b {
    display: block;
    font-size: var(--t-lead);
    font-weight: 600;
    letter-spacing: -0.026em;
    line-height: 1.3;
    white-space: nowrap;
    transform-origin: 0 0;
    transition: transform var(--d-move) var(--drawer);
  }
  .front .bd b {
    transform: scale(1.3);
  }
  .bd small {
    display: block;
    margin-top: 9px;
    font-size: var(--t-micro);
    opacity: 0;
    transition: opacity var(--d-quick) ease;
  }
  .front small {
    opacity: 0.7;
  }
  .right .hd,
  .right .bd {
    left: var(--hide);
  }
  .void {
    color: var(--ink);
    box-shadow: none;
  }
  .void .mat {
    background: color-mix(in srgb, var(--pearl) 25%, transparent);
    box-shadow: none;
    outline: 1.5px dashed var(--ink-faint);
    outline-offset: -2px;
  }
  :global([data-theme='dark']) .dyed {
    filter: brightness(0.86);
  }
  @media (hover: hover) {
    .card:not(.front):hover {
      transform: translate3d(var(--x), calc(var(--y) - 8px), 0) scale(var(--sc));
    }
  }
</style>
