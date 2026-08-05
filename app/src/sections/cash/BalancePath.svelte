<script lang="ts">
  // The balance day by day: expected line, the low band without estimates, what falls due, a crosshair.
  import { untrack } from 'svelte';
  import type { Outlook } from '../../lib/api/types';
  import { day, money, weekday } from '../../lib/format';
  import { axis } from '../../lib/format';
  import { reduced } from '../../lib/design/motion';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import VirtualRows from '../../lib/ui/VirtualRows.svelte';

  let {
    base,
    changed = null,
    onopen,
  }: { base: Outlook; changed?: Outlook | null; onopen: (date: string, el: HTMLElement) => void } = $props();

  let view = $state('chart'),
    w = $state(0),
    h = $state(0),
    at = $state<number | null>(null);
  const shown = $derived(changed ?? base);
  const L = 40,
    R = 8,
    T = 8,
    B = 30;
  const n = $derived(base.days.length);

  // The lines glide from where they were to where they are now.
  type Lines = { e: number[]; l: number[] };
  let lines = $state.raw<Lines>({ e: [], l: [] });
  let raf = 0;
  $effect(() => {
    const to = { e: shown.days.map((d) => d.expected.minor), l: shown.days.map((d) => d.low.minor) };
    // Not a dependency: this effect writes `lines`, and reading it here would start it again on every frame.
    const from = untrack(() => lines);
    cancelAnimationFrame(raf);
    if (reduced() || from.e.length !== to.e.length) {
      queueMicrotask(() => (lines = to));
      return;
    }
    const t0 = performance.now();
    const step = (t: number) => {
      const p = Math.min(1, (t - t0) / 240),
        k = 1 - Math.pow(1 - p, 3);
      const mix = (a: number[], b: number[]) => b.map((v, i) => a[i]! + (v - a[i]!) * k);
      lines = { e: mix(from.e, to.e), l: mix(from.l, to.l) };
      if (p < 1) raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  });

  const all = $derived([...base.days, ...shown.days].flatMap((d) => [d.expected.minor, d.low.minor]));
  const hi = $derived(Math.max(0, ...all) * 1.08 || 1),
    lo = $derived(Math.min(0, ...all) * 1.15);
  const x = (i: number) => L + (i * (w - L - R)) / Math.max(1, n - 1);
  const y = (v: number) => T + ((hi - v) / (hi - lo)) * (h - T - B);
  const path = (v: number[]) => v.map((p, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)} ${y(p).toFixed(1)}`).join('');
  const band = $derived(
    lines.e.length
      ? path(lines.e) +
          [...lines.l.keys()]
            .reverse()
            .map((i) => `L${x(i).toFixed(1)} ${y(lines.l[i]!).toFixed(1)}`)
            .join('') +
          'Z'
      : '',
  );
  const out = $derived(Math.max(1, ...shown.days.map((d) => Math.abs(d.outflows.minor))));
  const grid = $derived.by(() => {
    const step = 10 ** Math.floor(Math.log10((hi - lo) / 2 || 1));
    const s = (hi - lo) / step > 5 ? step * 2 : step;
    const v: number[] = [];
    for (let t = Math.ceil(lo / s) * s; t <= hi; t += s) v.push(t);
    return v;
  });
  const mondays = $derived(base.days.map((d, i) => ({ d, i })).filter(({ d }) => weekday(d.date) === 'Monday'));
  const readAt = $derived(
    Math.min(
      n - 1,
      at ??
        Math.max(
          0,
          shown.days.findIndex((d) => d.date === shown.lowest_low.date),
        ),
    ),
  );
  const read = $derived(shown.days[readAt]);

  function pointer(e: PointerEvent) {
    const r = (e.currentTarget as Element).getBoundingClientRect();
    at = Math.max(0, Math.min(n - 1, Math.round(((e.clientX - r.left - L) / Math.max(1, r.width - L - R)) * (n - 1))));
  }
  function key(e: KeyboardEvent) {
    const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (d) at = Math.max(0, Math.min(n - 1, readAt + d * (e.shiftKey ? 7 : 1)));
    else if (e.key === 'Home') at = 0;
    else if (e.key === 'End') at = n - 1;
    else if (e.key === 'Enter' || e.key === ' ') onopen(read!.date, e.currentTarget as HTMLElement);
    else return;
    e.preventDefault();
  }
</script>

<div class="bp">
  <header>
    <div class="ti">
      <h2>Balance path</h2>
      <p>
        {changed
          ? 'With your what-if. Dashed: without it.'
          : 'An estimate. Shaded: if estimated money does not arrive.'}
      </p>
    </div>
    <Segmented
      size="s"
      label="View"
      options={[
        { id: 'chart', label: 'Chart' },
        { id: 'table', label: 'Table' },
      ]}
      bind:value={view}
    />
  </header>
  {#if view === 'chart'}
    {#if read}<p class="read num" aria-live="polite">
        <b>{weekday(read.date).slice(0, 3)}, {day(read.date)}</b>
        <span>Expected <b>{money(read.expected)}</b></span>
        <span>Without estimates <b class={{ neg: read.low.minor < 0 }}>{money(read.low)}</b></span>
        {#if read.outflows.minor}<span>Out {money(read.outflows)}</span>{/if}
        {#if read.inflows.minor}<span>In {money(read.inflows)}</span>{/if}
      </p>{/if}
    <div class="plot" bind:clientWidth={w} bind:clientHeight={h}>
      {#if w && h}
        <svg
          width={w}
          height={h}
          role="slider"
          tabindex="0"
          aria-label="Balance by day. Left and right arrows read a day, Enter opens its week."
          aria-valuemin={1}
          aria-valuemax={n}
          aria-valuenow={readAt + 1}
          aria-valuetext={read
            ? `${day(read.date)}: expected ${money(read.expected)}, without estimates ${money(read.low)}`
            : ''}
          onpointermove={pointer}
          onpointerleave={() => (at = null)}
          onkeydown={key}
          onclick={(e) => read && onopen(read.date, e.currentTarget as unknown as HTMLElement)}
        >
          {#each grid as g (g)}<line
              x1={L}
              x2={w - R}
              y1={y(g)}
              y2={y(g)}
              class={g === 0 && lo < 0 ? 'zero' : 'gl'}
            /><text x={L - 7} y={y(g) + 4} text-anchor="end">{axis(g, base.opening.currency)}</text>{/each}
          <path d={band} class="band" />
          {#if changed}<path d={path(base.days.map((d) => d.expected.minor))} class="was" />{/if}
          <path d={path(lines.l)} class="low" />
          <path d={path(lines.e)} class="exp" />
          {#each shown.days as d, i (d.date)}
            <line x1={x(i)} x2={x(i)} y1={h - B + 2} y2={h - B + 5} class="tick" />
            {#if d.outflows.minor}<line
                x1={x(i)}
                x2={x(i)}
                y1={h - B + 2}
                y2={h - B + 5 + (Math.abs(d.outflows.minor) / out) * 9}
                class="ev"
              />{/if}
          {/each}
          {#each mondays as m (m.d.date)}<text x={x(m.i)} y={h - 2} text-anchor="middle">{day(m.d.date)}</text>{/each}
          {#if read}
            <line x1={x(readAt)} x2={x(readAt)} y1={T} y2={h - B} class="cross" />
            <circle cx={x(readAt)} cy={y(lines.e[readAt] ?? 0)} r="5" class="dot" />
            <circle cx={x(readAt)} cy={y(lines.l[readAt] ?? 0)} r="3.5" class="dot hollow" />
          {/if}
        </svg>
      {/if}
    </div>
  {:else}
    <div class="table">
      <div class="th" aria-hidden="true">
        <span>Day</span><span>In</span><span>Out</span><span>Expected</span><span>Without estimates</span>
      </div>
      <div class="rows">
        <VirtualRows items={shown.days} rowH={34} label="Balance by day" key={(d) => d.date}>
          {#snippet row(d)}
            <button class="tr num" onclick={(e) => onopen(d.date, e.currentTarget)}>
              <span>{day(d.date)}</span><span>{d.inflows.minor ? money(d.inflows) : ''}</span><span>
                {d.outflows.minor ? money(d.outflows) : ''}
              </span><span>{money(d.expected)}</span><span class={{ neg: d.low.minor < 0 }}>{money(d.low)}</span>
            </button>
          {/snippet}
        </VirtualRows>
      </div>
    </div>
  {/if}
</div>

<style>
  .bp {
    height: 100%;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 10px;
  }
  .ti {
    min-width: 0;
  }
  h2 {
    font-size: 1.125rem;
    font-weight: 600;
    letter-spacing: -0.025em;
    line-height: 1.25;
  }
  header p {
    font-size: var(--t-micro);
    color: var(--ink-3);
    line-height: 1.3;
  }
  .read {
    display: flex;
    flex-wrap: wrap;
    column-gap: 14px;
    margin: 6px 0 2px;
    font-size: var(--t-micro);
    color: var(--ink-2);
    min-height: 34px;
    align-content: center;
  }
  .read span {
    white-space: nowrap;
  }
  .read b {
    color: var(--ink);
    font-weight: 620;
  }
  .neg,
  .read .neg {
    color: var(--st-late);
  }
  .plot {
    flex: 1;
    min-height: 0;
    position: relative;
  }
  svg {
    position: absolute;
    inset: 0;
    overflow: visible;
    border-radius: 10px;
    touch-action: none;
  }
  text {
    font-size: 11.5px;
    fill: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  path {
    fill: none;
    stroke-linejoin: round;
    stroke-linecap: round;
  }
  .gl {
    stroke: var(--grid);
    stroke-dasharray: 2 4;
  }
  .zero {
    stroke: var(--st-late);
    stroke-width: 1.2;
    stroke-dasharray: 4 4;
  }
  .band {
    fill: var(--graphite);
    opacity: 0.09;
    stroke: none;
  }
  .exp {
    stroke: var(--graphite);
    stroke-width: 2.4;
  }
  .low {
    stroke: var(--ink-3);
    stroke-width: 1.2;
  }
  .was {
    stroke: var(--ink-3);
    stroke-width: 1.5;
    stroke-dasharray: 5 4;
  }
  .tick {
    stroke: var(--bar);
  }
  .ev {
    stroke: var(--graphite);
    stroke-width: 2.5;
  }
  .cross {
    stroke: var(--ink-faint);
    stroke-width: 1;
  }
  .dot {
    fill: var(--graphite);
  }
  .hollow {
    fill: var(--shelf);
    stroke: var(--graphite);
    stroke-width: 1.6;
  }
  .table {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    margin-top: 10px;
  }
  .rows {
    flex: 1;
    min-height: 0;
  }
  .th,
  .tr {
    display: grid;
    grid-template-columns: minmax(0, 0.8fr) repeat(3, minmax(0, 1fr)) minmax(0, 1.2fr);
    gap: 6px;
    padding: 0 10px;
    text-align: right;
    font-size: var(--t-micro);
    white-space: nowrap;
  }
  .th span:first-child,
  .tr span:first-child {
    text-align: left;
  }
  .th {
    color: var(--ink-3);
    padding-bottom: 4px;
    border-bottom: 1px solid var(--line);
  }
  .tr {
    width: 100%;
    height: 34px;
    align-items: center;
    border-radius: 12px;
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .tr:hover {
    background: var(--pearl);
    color: var(--on-pearl);
  }
</style>
