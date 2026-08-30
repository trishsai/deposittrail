<script lang="ts">
  // Category swatches standing behind the shelf. The chosen one comes forward; names wrap, never clip.
  interface Item {
    id: string;
    title: string;
    figure: string;
    note: string;
    color: string;
    share: number;
  }
  let {
    items,
    sel = null,
    width,
    height,
    onpick,
    onopen,
  }: {
    items: Item[];
    sel?: string | null;
    width: number;
    height: number;
    onpick: (id: string) => void;
    onopen: (id: string, el: HTMLElement) => void;
  } = $props();
  const PAD = 22;
  const front = $derived(Math.max(148, Math.min(Math.max(186, width * 0.17), width * 0.22)));
  const fit = $derived(Math.max(1, Math.floor((width - PAD * 2 - front) / 92)));
  // Too many to stand side by side: the smallest wait behind a last card.
  const shown = $derived.by(() => {
    if (items.length <= fit + 1) return items;
    const head = items.slice(0, fit);
    const picked = items.slice(fit).find((i) => i.id === sel);
    if (picked) head[head.length - 1] = picked;
    return head;
  });
  const rest = $derived(items.filter((i) => !shown.includes(i)));
  const n = $derived(shown.length + (rest.length ? 1 : 0));
  const slot = $derived(Math.min(Math.max(118, width * 0.13), (width - PAD * 2 - front) / Math.max(1, n - 1)));
  const at = $derived(
    Math.max(
      0,
      shown.findIndex((i) => i.id === sel),
    ),
  );
  const left = $derived((width - front - slot * (n - 1)) / 2);
  const room = $derived(Math.max(96, Math.min(300, height - 270)));
  const max = $derived(Math.max(...items.map((i) => i.share), 0.0001));
  const x = (i: number) => left + (i <= at ? i * slot : (i - 1) * slot + front) - (i > at ? front - slot : 0);
  const tall = (share: number, on: boolean) => (on ? room : room * (0.62 + 0.26 * (share / max)));
  let els: HTMLElement[] = $state([]),
    cycle = $state(0);
  const key = (e: KeyboardEvent) => {
    const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    const i = Math.max(0, Math.min(shown.length - 1, at + d));
    onpick(shown[i]!.id);
    els[i]?.focus();
  };
</script>

<div class={['sf', sel && 'chosen']} role="toolbar" tabindex="-1" aria-label="Spending categories" onkeydown={key}>
  {#each shown as it, i (it.id)}{const on = $derived(it.id === sel)}<button
      bind:this={els[i]}
      class={['c stand', on && 'on', i > at && 'right', tall(it.share, i === at) < 88 && 'low']}
      aria-pressed={on}
      tabindex={i === at ? 0 : -1}
      aria-label="{it.title}: {it.figure}. {it.note}"
      style:--c={it.color}
      style:width="{front}px"
      style:height="{room + 40}px"
      style:z-index={30 - Math.abs(i - at)}
      style:--x="{x(i)}px"
      style:--y="{room - tall(it.share, i === at)}px"
      style:--in="{i === at ? 0 : front - slot}px"
      style:--w="{i === at ? front : slot}px"
      onclick={() => (on ? onopen(it.id, els[i]!) : onpick(it.id))}
    >
      <span class="mat" aria-hidden="true"></span>
      <span class="tx">
        <span class="t">{it.title}</span>
        <b class="num">{it.figure}</b>
        {#if i === at}<small>{it.note}</small>{/if}
      </span>
    </button>{/each}
  {#if rest.length}<button
      class="c stand right more"
      style:width="{front}px"
      style:height="{room + 40}px"
      style:--x="{x(n - 1)}px"
      style:--y="{room * 0.4}px"
      style:--in="{front - slot}px"
      style:--w="{slot}px"
      aria-label="Next of {rest.length} more categories"
      onclick={() => onpick(rest[cycle++ % rest.length]!.id)}
    >
      <span class="mat" aria-hidden="true"></span><span class="tx"><span class="t">{rest.length} more</span></span>
    </button>{/if}
</div>

<style>
  .sf {
    position: absolute;
    inset: 0;
    /* clip, not hidden: focusing a card must not scroll the fan up into the headline */
    overflow: clip;
  }
  .c {
    position: absolute;
    left: 0;
    bottom: -40px;
    border-radius: 24px;
    color: var(--on-mat);
    box-shadow: var(--sh-card);
    transform: translate3d(var(--x), var(--y), 0);
    transition: transform var(--d-open) var(--drawer);
  }
  .mat {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background:
      radial-gradient(circle at 128% 122%, transparent 50%, rgba(255, 255, 255, 0.5) 55%, transparent 62%),
      radial-gradient(70% 46% at 40% 2%, rgba(255, 255, 255, 0.7), transparent 80%),
      linear-gradient(155deg, color-mix(in oklab, var(--c) 20%, #fbfbfc), color-mix(in oklab, var(--c) 52%, #ecebec));
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.95);
  }
  :global([data-theme='dark']) .mat {
    filter: brightness(0.9);
  }
  /* One colour leads at a time: the others keep their hue but fall quiet. */
  .mat {
    transition: filter 420ms ease;
  }
  .chosen .c:not(.on) .mat {
    filter: saturate(0.42);
  }
  :global([data-theme='dark']) .chosen .c:not(.on, .more) .mat {
    filter: saturate(0.5) brightness(0.72);
  }
  .tx {
    position: absolute;
    top: 13px;
    left: calc(var(--in) + 10px);
    width: calc(var(--w) - 14px);
    display: block;
    line-height: 1.2;
  }
  .c:not(.right) .tx {
    left: 12px;
    width: calc(var(--w) - 16px);
  }
  .t {
    display: block;
    font: 360 var(--t-lead)/1.18 var(--serif);
  }
  b {
    display: block;
    margin-top: 5px;
    font-size: var(--t-body);
    font-weight: 600;
    letter-spacing: -0.026em;
  }
  /* A short card has room for two small lines above its amount. */
  .low .tx {
    top: 10px;
  }
  .low .t {
    font-size: var(--t-body);
    line-height: 1.12;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  .low b {
    margin-top: 3px;
  }
  .more {
    color: var(--ink);
  }
  .more .mat {
    background: var(--glass);
    box-shadow: inset 0 0 0 1px var(--glass-edge);
    filter: none;
  }
  .on b {
    font-size: var(--t-title);
  }
  .on .t {
    font-size: var(--t-lead);
  }
  small {
    display: block;
    font-size: var(--t-micro);
    opacity: 0.75;
    margin-top: 4px;
  }
  @media (hover: hover) {
    .c:not(.on):hover {
      transform: translate3d(var(--x), calc(var(--y) - 8px), 0);
    }
  }
</style>
