<script lang="ts">
  // One week: what opens it, what comes in, what goes out, and why it is tight.
  import { day, money, span, weekday, words } from '../../lib/format';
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
  const top = $derived(Math.max(1, ...(d?.days.flatMap((x) => [x.inflows.minor, x.outflows.minor]) ?? [])));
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
  {#if d?.items.length}<ol class="week" aria-label="Day by day">
      {#each d.days as x (x.date)}
        <li>
          <span class="bars" aria-hidden="true">
            <i style:height="{(x.inflows.minor / top) * 100}%"></i>
            <u style:height="{(x.outflows.minor / top) * 100}%"></u>
          </span>
          <b>{weekday(x.date).slice(0, 3)} <span class="num">{+x.date.slice(8)}</span></b>
          <small class="num">
            {#if x.inflows.minor}<span>In {money(x.inflows, { whole: true })}</span>{/if}
            {#if x.outflows.minor}<span>Out {money(x.outflows, { whole: true })}</span>{/if}
          </small>
        </li>
      {/each}
    </ol>{/if}
  {#if unsaved}<p class="dim">Shown without your unsaved what-if. Save it to see its effect day by day.</p>{/if}
  {#if q.error}<p role="alert">{q.error.message}</p>
  {:else if d && !d.items.length}<p>Nothing is due and nothing is expected in this week.</p>
  {:else if d}<CashRows items={d.items} days={d.days} />{/if}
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
    letter-spacing: -0.025em;
  }
  .week {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    gap: 6px;
    margin: 0 0 18px;
    padding: 14px 16px 12px;
    list-style: none;
    border-radius: 26px;
    background: var(--well);
  }
  .week li {
    display: grid;
    grid-template-rows: 64px auto 2.6em;
    gap: 5px;
    min-width: 0;
  }
  .bars {
    display: flex;
    align-items: flex-end;
    gap: 3px;
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .bars > * {
    width: 14px;
    min-height: 0;
    border-radius: 4px 4px 0 0;
  }
  /* Fine lines for money in, solid for money out, as on the week cards. */
  .bars i {
    background: repeating-linear-gradient(90deg, var(--bar) 0 1.4px, transparent 1.4px 4px);
  }
  .bars u {
    background: var(--graphite);
  }
  .week b {
    font-size: var(--t-label);
    font-weight: 600;
    white-space: nowrap;
  }
  .week small {
    display: grid;
    align-content: start;
    font-size: var(--t-micro);
    line-height: 1.3;
    color: var(--ink-2);
    white-space: nowrap;
  }
</style>
