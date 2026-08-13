<script lang="ts">
  // Why cash moved: the steps build from the starting balance to the ending one.
  import { openDrill } from '../../lib/evidence/open';
  import { day, money, words } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import Missing from '../../lib/ui/Missing.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  let _: { close?: () => void } = $props();
  const business_id = app.business!.id;
  let kind = $state('month');
  const q = query('cash_bridge', () => ({ business_id, period: { kind: kind as 'month' | 'quarter' | 'year' } }));
  const b = $derived(q.data?.state === 'ok' ? q.data.data : null);
  // Bar positions only. Every amount shown comes from the engine as it is.
  const bars = $derived.by(() => {
    if (!b) return [];
    let at = b.start_cash.minor;
    const spans = b.steps.map((s) => {
      const from = at;
      at += s.amount.minor;
      return { step: s, from, to: at };
    });
    const all = [0, b.start_cash.minor, b.end_cash.minor, ...spans.map((s) => s.to)];
    const lo = Math.min(...all),
      size = Math.max(...all) - lo || 1;
    const x = (v: number) => ((v - lo) / size) * 100;
    const seg = (a: number, z: number) => ({ left: x(Math.min(a, z)), width: Math.max(0.6, Math.abs(x(z) - x(a))) });
    return [
      { key: 'start', step: null, amount: b.start_cash, ...seg(0, b.start_cash.minor) },
      ...spans.map((s) => ({ key: s.step.key, step: s.step, amount: s.step.amount, ...seg(s.from, s.to) })),
      { key: 'end', step: null, amount: b.end_cash, ...seg(0, b.end_cash.minor) },
    ];
  });
  const up = $derived(!!b?.previous_sales && b.sales.minor > b.previous_sales.minor);
</script>

<SheetFrame
  title={up ? 'Why cash is tight when sales are up' : 'Where the cash went'}
  sub={words(b?.headline ?? '')}
  ready={!!q.data || !!q.error}
>
  {#snippet lead()}
    <div class="pick">
      <Segmented
        size="s"
        label="Period"
        options={[
          { id: 'month', label: 'This month' },
          { id: 'quarter', label: 'This quarter' },
          { id: 'year', label: 'This year' },
        ]}
        bind:value={kind}
      />
      <span>An estimate of why, built from your records.</span>
    </div>
  {/snippet}
  {#if q.error}<p role="alert">{q.error.message}</p>
  {:else if q.data?.state === 'not_available'}<Missing reason={q.data.reason} needs={q.data.needs} />
  {:else if b}
    {#key b.period.label}
      <div class="well">
        <ol>
          {#each bars as r, i (r.key)}<li style:--i={i}>
              <svelte:element
                this={r.step ? 'button' : 'div'}
                class={['row', !r.step && 'total']}
                role={r.step ? 'button' : undefined}
                onclick={r.step
                  ? (e: Event) => openDrill(e.currentTarget as HTMLElement, r.step!.drill, r.step!.label)
                  : undefined}
              >
                <span class="t">
                  <b>
                    {r.step?.label ??
                      (r.key === 'start' ? `Cash on ${day(b.period.start)}` : `Cash on ${day(b.period.end)}`)}
                  </b>
                  {#if r.step}<small>{r.step.explanation}</small>{/if}
                </span>
                <span class="track" aria-hidden="true">
                  <i
                    class={[!r.step ? 'sum' : r.amount.minor < 0 ? 'down' : 'up']}
                    style:left="{r.left}%"
                    style:width="{r.width}%"
                  ></i>
                </span>
                <span class="a num">{money(r.amount, { sign: !!r.step })}</span>
              </svelte:element>
            </li>{/each}
        </ol>
      </div>
    {/key}
    {#if b.missing_data.length}<p class="dim">Not included: {b.missing_data.join('; ')}.</p>{/if}
  {/if}
</SheetFrame>

<style>
  .pick {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 14px;
    margin-top: 16px;
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  .row {
    width: 100%;
    display: grid;
    grid-template-columns: minmax(0, 1.1fr) minmax(0, 1fr) 116px;
    align-items: center;
    gap: 16px;
    padding: 8px 12px;
    border-radius: 18px;
    animation: in var(--d-open) var(--arrive) backwards;
    animation-delay: calc(var(--i) * 80ms);
  }
  button.row:hover {
    background: var(--sheet-2);
  }
  .t {
    display: grid;
    line-height: 1.3;
  }
  .t b {
    font-weight: 560;
  }
  small {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .track {
    position: relative;
    height: 22px;
  }
  .track i {
    position: absolute;
    top: 0;
    bottom: 0;
    border-radius: 5px;
  }
  .sum {
    background: var(--graphite);
  }
  .up {
    background: repeating-linear-gradient(90deg, var(--bar-on) 0 2px, transparent 2px 4px);
  }
  .down {
    box-shadow: inset 0 0 0 1.5px var(--bar-on);
  }
  .a {
    text-align: right;
    font-weight: 600;
  }
  .total .t b,
  .total .a {
    font-weight: 680;
  }
  .dim {
    color: var(--ink-3);
    font-size: var(--t-label);
    margin-top: 10px;
  }
  @keyframes in {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
</style>
