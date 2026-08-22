<script lang="ts">
  // The lowest point ahead, and the largest payments of the heaviest week on the way to it.
  import type { OutlookDay, WeekSummary } from '../../lib/api/types';
  import { openRef } from '../../lib/evidence/open';
  import { day, money } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { payoutTitle } from '../../lib/ui/route';
  import Button from '../../lib/ui/Button.svelte';
  import Panel from '../../lib/ui/Panel.svelte';

  let {
    low,
    weeks,
    onopen,
  }: { low: OutlookDay; weeks: WeekSummary[]; onopen: (start: string, from: HTMLElement) => void } = $props();

  const heavy = $derived(
    weeks.filter((w) => w.week_start <= low.date).sort((a, b) => b.outflows.minor - a.outflows.minor)[0],
  );
  const q = query('cash_week_get', () =>
    app.business && heavy ? { business_id: app.business.id, week_start: heavy.week_start, scenario_id: null } : null,
  );
  const bills = $derived(
    (q.data?.items ?? [])
      .filter((i) => i.amount.minor < 0)
      .sort((a, b) => a.amount.minor - b.amount.minor)
      .slice(0, 4),
  );
</script>

<Panel class="lowp" r={36} ring={7} fill="var(--well)" edge="none">
  <div class="body">
    <h2>Lowest point</h2>
    <p>
      <b class="num">{money(low.low)}</b> on {day(low.date)} if estimated money does not arrive.
      {#if heavy}The heaviest week before it starts {day(heavy.week_start)}, with
        <span class="num">{money(heavy.outflows)}</span> due.{/if}
    </p>
    <!-- Its room is held while the week is read, so nothing moves when it arrives. -->
    <div class="bills">
      {#each bills as i, n (n)}
        <button
          class="l"
          disabled={!i.ref}
          onclick={(e) => i.ref && openRef(e.currentTarget, i.ref, payoutTitle(i.label))}
        >
          <span>{payoutTitle(i.label)}<small>{day(i.date)}</small></span>
          <b class="num">{money({ ...i.amount, minor: -i.amount.minor })}</b>
        </button>
      {/each}
    </div>
    {#if heavy}<Button size="s" onclick={(e) => onopen(heavy.week_start, e.currentTarget)}>Open that week</Button>{/if}
  </div>
</Panel>

<style>
  .body {
    padding: 16px 20px;
    display: grid;
    gap: 6px;
    justify-items: start;
  }
  h2 {
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.025em;
  }
  p {
    font-size: var(--t-label);
    color: var(--ink-2);
    line-height: 1.4;
  }
  p b {
    color: var(--ink);
  }
  .bills {
    width: 100%;
    min-height: 164px;
  }
  .l {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    padding: 4px 0;
    font-size: var(--t-label);
    line-height: 1.3;
  }
  .l span {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  small {
    display: block;
    font-size: var(--t-micro);
    color: var(--ink-3);
  }
  .l b {
    font-weight: 600;
    white-space: nowrap;
  }
</style>
