<script lang="ts">
  // One week: what opens it, what comes in, what goes out, and why it is tight.
  import { day, money, span, words } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import CashRows from './CashRows.svelte';
  let {
    week,
    scenario = null,
    unsaved = false,
  }: { week: string; scenario?: number | null; unsaved?: boolean; close?: () => void } = $props();
  const business_id = app.business!.id;
  const q = query('cash_week_get', () => ({ business_id, week_start: week, scenario_id: scenario }));
  const d = $derived(q.data);
</script>

<SheetFrame
  title={d ? `Week of ${span(d.summary.week_start, d.summary.week_end)}` : `Week of ${day(week)}`}
  ready={!!d || !!q.error}
  sub={(d?.summary.reason && words(d.summary.reason)) ??
    (d?.summary.outflows_exceed_expected
      ? 'More goes out this week than is expected to come in. The balance covers the difference.'
      : d
        ? 'The balance covers this week.'
        : '')}
>
  {#snippet lead()}
    {#if d}<dl>
        {#if d.opening_balance}<div>
            <dt>Opens with</dt>
            <dd class="num">{money(d.opening_balance)}</dd>
          </div>{/if}
        <div>
          <dt>Expected in</dt>
          <dd class="num">{money(d.summary.inflows)}</dd>
        </div>
        <div>
          <dt>Due out</dt>
          <dd class="num">{money(d.summary.outflows)}</dd>
        </div>
        {#if d.lowest_balance}<div>
            <dt>Lowest balance</dt>
            <dd class="num">{money(d.lowest_balance)}</dd>
          </div>{/if}
      </dl>{/if}
  {/snippet}
  {#if unsaved}<p class="dim">Shown without your unsaved what-if. Save it to see its effect day by day.</p>{/if}
  {#if q.error}<p role="alert">{q.error.message}</p>
  {:else if d && !d.items.length}<p>Nothing is due and nothing is expected in this week.</p>
  {:else if d}<CashRows items={d.items} />{/if}
</SheetFrame>

<style>
  dl {
    display: flex;
    flex-wrap: wrap;
    gap: 34px;
    margin: 16px 0 0;
  }
  dt {
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  dd {
    margin: 0;
    font-size: var(--t-figure);
    font-weight: 600;
    letter-spacing: -0.03em;
  }
</style>
