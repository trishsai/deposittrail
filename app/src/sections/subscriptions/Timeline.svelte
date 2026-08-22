<script lang="ts">
  import { untrack } from 'svelte';
  // Sixty days of commitments on one track: a token stands at each expected charge, taller for
  // larger amounts. Drag or use the arrow keys to travel.
  import type { RecurringSummary, RenewalEntry } from '../../lib/api/types';
  import { day, days, money } from '../../lib/format';

  let {
    entries,
    series,
    asOf,
    sel = $bindable(0),
    width,
    height,
    onopen,
  }: {
    entries: RenewalEntry[];
    series: Map<number, RecurringSummary>;
    asOf: string;
    sel?: number;
    width: number;
    height: number;
    onopen: (e: RenewalEntry, el: HTMLElement) => void;
  } = $props();
  const DAY = 30,
    PAD = 46,
    BASE = 26,
    SPAN = 60;
  const total = PAD * 2 + SPAN * DAY;
  const tall = $derived(Math.max(86, Math.min(340, height - 280)));
  const max = $derived(Math.max(1, ...entries.map((e) => e.amount.minor)));

  const tokens = $derived.by(() => {
    const byDay = new Map<string, number>();
    for (const e of entries) byDay.set(e.date, (byDay.get(e.date) ?? 0) + 1);
    const seen = new Map<string, number>();
    return entries.map((e) => {
      const n = byDay.get(e.date)!,
        k = seen.get(e.date) ?? 0;
      seen.set(e.date, k + 1);
      const w = n === 1 ? 22 : Math.max(8, Math.floor((DAY - 3) / n) - 1);
      const x = PAD + days(asOf, e.date) * DAY + (n === 1 ? 0 : (k - (n - 1) / 2) * (w + 2));
      const s = series.get(e.series.id);
      return {
        e,
        x,
        w,
        h: 22 + (tall - 22) * Math.sqrt(Math.max(0, e.amount.minor) / max),
        up: !!s?.flags.includes('price_increase'),
        trial: !!s?.flags.includes('trial_to_paid'),
        off: s?.classification === 'canceled',
      };
    });
  });
  // Names go where there is room, the largest charges first. The selected one is always named.
  const names = $derived.by(() => {
    const placed: { l: number; r: number; b: number; t: number }[] = [];
    const out = new Map<number, number>();
    const order = tokens
      .map((t, i) => ({ t, i }))
      .sort((a, b) => +(b.i === sel) - +(a.i === sel) || b.t.e.amount.minor - a.t.e.amount.minor);
    for (const { t, i } of order) {
      const half = (t.e.name.length * 6.6 + 8) / 2,
        box = { l: t.x - half, r: t.x + half, b: t.h + 4, t: t.h + 22 };
      const clear =
        placed.every((p) => box.r < p.l || box.l > p.r || box.b > p.t || box.t < p.b) &&
        tokens.every((o, k) => k === i || box.r < o.x - o.w / 2 || box.l > o.x + o.w / 2 || box.b > o.h);
      if (clear || i === sel) {
        placed.push(box);
        out.set(i, box.b);
      }
    }
    return out;
  });

  let pan = $state(0),
    dragging = $state(false),
    moved = 0;
  const clamp = (v: number) => Math.max(0, Math.min(total - width, v));
  let els: HTMLElement[] = $state([]);
  function reveal(i: number) {
    const t = tokens[i];
    if (t && (t.x - pan < PAD || t.x - pan > width - PAD)) pan = clamp(t.x - width / 2);
  }
  // Follows the selection only; dragging away from it is allowed.
  $effect(() => {
    const i = sel;
    untrack(() => reveal(i));
  });
  function key(e: KeyboardEvent) {
    const to =
      e.key === 'ArrowRight'
        ? sel + 1
        : e.key === 'ArrowLeft'
          ? sel - 1
          : e.key === 'Home'
            ? 0
            : e.key === 'End'
              ? tokens.length - 1
              : null;
    if (to === null) return;
    e.preventDefault();
    sel = Math.max(0, Math.min(tokens.length - 1, to));
    els[sel]?.focus({ preventScroll: true });
  }
  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    const x0 = e.clientX,
      from = pan;
    moved = 0;
    const move = (m: PointerEvent) => {
      moved = Math.max(moved, Math.abs(m.clientX - x0));
      if (moved > 4) {
        dragging = true;
        pan = clamp(from - (m.clientX - x0));
      }
    };
    const up = () => {
      dragging = false;
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', up);
      removeEventListener('pointercancel', up);
    };
    addEventListener('pointermove', move);
    addEventListener('pointerup', up);
    addEventListener('pointercancel', up);
  }
  // A name that would be cut by the edge of the window is left out.
  const inView = (x: number, name: string) => {
    const half = (name.length * 6.6 + 8) / 2;
    return x - half >= pan && x + half <= pan + width;
  };
  const ticks = $derived(
    Array.from({ length: 9 }, (_, i) => {
      const d = new Date(asOf + 'T00:00:00Z');
      d.setUTCDate(d.getUTCDate() + i * 7);
      return { x: PAD + i * 7 * DAY, label: i ? day(d.toISOString()) : 'Today' };
    }),
  );
</script>

<div
  class={['line', dragging && 'drag']}
  role="toolbar"
  tabindex="-1"
  aria-label="Expected charges over the next 60 days. Arrow keys travel."
  style:height="{tall + BASE + 30}px"
  onkeydown={key}
  onpointerdown={down}
  onwheel={(e) => {
    const d = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.shiftKey ? e.deltaY : 0;
    if (d) pan = clamp(pan + d);
  }}
>
  <div class="track" style:width="{total}px" style:transform="translateX({-pan}px)">
    <div class="axis" aria-hidden="true">
      {#each ticks as t, i (i)}
        {#if inView(t.x, t.label)}<span class={['tick', !i && 'today']} style:left="{t.x}px">{t.label}</span>{/if}
      {/each}
    </div>
    <i class="now" style:left="{PAD}px" aria-hidden="true"></i>
    {#each tokens as t, i (t.e.series.id + t.e.date + t.e.basis)}
      <button
        bind:this={els[i]}
        class={['token', i === sel && 'on', t.up && 'up', t.trial && 'trial', t.off && 'off', t.w === 22 && 'solo']}
        tabindex={i === sel ? 0 : -1}
        aria-pressed={i === sel}
        aria-label="{t.e.name}, {money(t.e.amount)}, {day(t.e.date, asOf)}{t.e.certainty === 'estimate'
          ? ', estimate'
          : ''}{t.up ? ', price went up' : ''}{t.trial ? ', was a trial' : ''}{t.off ? ', marked canceled' : ''}"
        title="{t.e.name}: {money(t.e.amount)}, {day(t.e.date, asOf)}"
        style:left="{t.x - t.w / 2}px"
        style:width="{t.w}px"
        style:height="{t.h}px"
        onclick={() => moved <= 4 && (i === sel ? onopen(t.e, els[i]!) : (sel = i))}
        onfocus={() => reveal(i)}
      >
        {#if t.up && t.w >= 14}<span aria-hidden="true">↑</span>{/if}
      </button>
      {#if names.has(i) && inView(t.x, t.e.name)}<span
          class={['nm', i === sel && 'on']}
          style:left="{t.x}px"
          style:bottom="{BASE + names.get(i)!}px"
        >
          {t.e.name}
        </span>{/if}
    {/each}
  </div>
</div>

<style>
  .line {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    overflow: clip;
    pointer-events: auto;
    cursor: grab;
    touch-action: pan-y;
  }
  .drag {
    cursor: grabbing;
  }
  .track {
    position: absolute;
    left: 0;
    top: 0;
    bottom: 0;
    transition: transform var(--d-open) var(--drawer);
  }
  .drag .track {
    transition: none;
  }
  .axis {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 26px;
    box-shadow: inset 0 1.5px 0 var(--rule);
    background: repeating-linear-gradient(90deg, var(--grid) 0 1px, transparent 1px 30px) 46px 0 / 30px 5px repeat-x;
  }
  .tick {
    position: absolute;
    top: 7px;
    transform: translateX(-50%);
    font-size: var(--t-micro);
    line-height: 14px;
    color: var(--ink-2);
    white-space: nowrap;
  }
  :global([data-theme='dark']) .tick {
    color: var(--ink);
  }
  .today {
    font-weight: 600;
    color: var(--ink);
  }
  .now {
    position: absolute;
    bottom: 26px;
    height: 34px;
    border-left: 1.5px solid var(--ink-3);
  }
  .token {
    position: absolute;
    bottom: 26px;
    border-radius: 9px 9px 3px 3px;
    display: grid;
    justify-items: center;
    align-content: start;
    padding-top: 3px;
    color: var(--on-mat);
    font-size: var(--t-micro);
    font-weight: 600;
    background:
      linear-gradient(160deg, rgba(255, 255, 255, 0.9), transparent 55%),
      linear-gradient(180deg, var(--sea-1), var(--sea-3));
    box-shadow:
      var(--sh-card),
      inset 0 0 0 1px color-mix(in srgb, var(--on-mat) 14%, transparent);
    transition: transform var(--d-quick) var(--arrive);
    transform-origin: 50% 100%;
  }
  /* It grows from the track, so the row of charges keeps its line. */
  @media (hover: hover) and (pointer: fine) {
    .token:not(.on):hover {
      transform: scale(1.12, 1.07);
      z-index: 1;
      box-shadow:
        inset 0 0 0 1.5px var(--edge-lit),
        0 -3px 14px -2px var(--cast);
    }
  }
  /* A lone charge has the whole day to press. */
  .solo::after {
    content: '';
    position: absolute;
    inset: 0 -4px;
  }
  .up {
    background:
      linear-gradient(160deg, rgba(255, 255, 255, 0.9), transparent 55%),
      linear-gradient(180deg, var(--up-1), var(--up-2));
  }
  .trial {
    background: linear-gradient(170deg, var(--iris-1), var(--iris-a) 40%, var(--iris-b) 75%, var(--iris-c));
  }
  .off {
    background: transparent;
    box-shadow: none;
    outline: 1.5px dashed var(--ink-3);
    outline-offset: -1px;
    color: var(--ink);
  }
  .token.on {
    background: linear-gradient(175deg, var(--graphite), var(--graphite-2));
    color: var(--on-graphite);
    transform: scaleY(1.04);
  }
  .nm {
    position: absolute;
    transform: translateX(-50%);
    white-space: nowrap;
    font-size: var(--t-micro);
    line-height: 16px;
    color: var(--ink-2);
    pointer-events: none;
  }
  .nm.on {
    color: var(--ink);
    font-weight: 600;
  }
  :global([data-theme='dark']) .token:not(.on, .off, .up, .trial) {
    background: linear-gradient(180deg, #8fd0ea, #2f7fb2);
  }
</style>
