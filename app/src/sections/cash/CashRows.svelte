<script lang="ts">
  // Money in and out, item by item. Known amounts are solid; estimates are outlined and say so.
  import type { CashItem, WeekDay } from '../../lib/api/types';
  import { openDrill, openRef } from '../../lib/evidence/open';
  import { day, money, plural, weekday, words } from '../../lib/format';
  import { payoutTitle } from '../../lib/ui/route';
  import Pill from '../../lib/ui/Pill.svelte';
  let { items, days: totals = [] }: { items: CashItem[]; days?: WeekDay[] } = $props();
  const days = $derived.by(() => {
    const by = new Map<string, CashItem[]>();
    for (const i of items) by.set(i.date, [...(by.get(i.date) ?? []), i]);
    return [...by.entries()];
  });
  const solid = (list: CashItem[]) => list.filter((i) => i.certainty !== 'estimate');
  // The estimates of one day fold into one dashed line each for money in and money out, with
  // the engine's total where it gives one; without it the line lists the amounts.
  const guesses = (list: CashItem[]) => {
    const est = list.filter((i) => i.certainty === 'estimate');
    return [est.filter((i) => i.amount.minor >= 0), est.filter((i) => i.amount.minor < 0)].filter((g) => g.length);
  };
  const named = (group: CashItem[]) => {
    if (group[0]!.amount.minor < 0) return 'Expected costs';
    return group.every((i) => i.kind === 'processor_payout') ? 'Expected card sales' : 'Expected money in';
  };
  const guessed = (date: string, group: CashItem[]) => {
    const t = totals.find((x) => x.date === date);
    if (!t) return group.map((i) => money(i.amount, { sign: true })).join(', ');
    const out = group[0]!.amount.minor < 0;
    return out
      ? money({ ...t.estimated_outflows, minor: -t.estimated_outflows.minor })
      : money(t.estimated_inflows, { sign: true });
  };
  function open(el: HTMLElement, i: CashItem) {
    if (i.ref && (i.ref.kind === 'vendor_bill' || i.ref.kind === 'invoice'))
      void openRef(el, i.ref, payoutTitle(i.label));
    else if (i.drill) void openDrill(el, i.drill, payoutTitle(i.label));
    else if (i.ref) void openRef(el, i.ref, payoutTitle(i.label));
  }
</script>

{#snippet item(i: CashItem)}
  <button class={['it hov', i.certainty]} disabled={!i.drill && !i.ref} onclick={(e) => open(e.currentTarget, i)}>
    <span class="t">
      <b>{words(payoutTitle(i.label))}</b>
      <small>{words(i.basis)}</small>
    </span>
    {#if i.certainty === 'estimate'}<Pill tone="unsure" icon="gap" label="Estimate" />{:else}<Pill
        tone="ok"
        icon="check"
        label="Confirmed"
      />{/if}
    <span class="a num">{money(i.amount, { sign: true })}</span>
  </button>
{/snippet}

{#each days as [date, list] (date)}
  <section>
    <h3 aria-level="2">{weekday(date)}, {day(date)}</h3>
    <ul>
      {#each solid(list) as i, n (n)}<li>{@render item(i)}</li>{/each}
      {#each guesses(list) as est, g (g)}
        <li>
          {#if est.length === 1}{@render item(est[0]!)}{:else}
            <details>
              <summary class="it estimate hov">
                <span class="t"><b>{named(est)}, {plural(est.length, 'estimate')}</b></span>
                <span class="a num">{guessed(date, est)}</span>
              </summary>
              <ul>
                {#each est as i, n (n)}<li>{@render item(i)}</li>{/each}
              </ul>
            </details>
          {/if}
        </li>
      {/each}
    </ul>
  </section>
{/each}

<style>
  h3 {
    position: sticky;
    top: -12px;
    z-index: 1;
    font-size: var(--t-label);
    font-weight: 600;
    padding: 14px 16px 6px;
    background: var(--veil);
  }
  /* Inside a well the day heading stays put: a sheet-coloured band would cut the well. */
  :global(.well) h3 {
    position: static;
    background: none;
  }
  details ul {
    margin-top: 5px;
  }
  summary {
    list-style: none;
    display: flex !important;
    justify-content: space-between;
    min-height: 44px;
  }
  summary::-webkit-details-marker {
    display: none;
  }
  ul {
    display: grid;
    gap: 5px;
  }
  .it {
    width: 100%;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto 112px;
    align-items: center;
    gap: 12px;
    padding: 9px 16px;
    border-radius: 20px;
  }
  .confirmed {
    background: var(--sheet-2);
  }
  .estimate {
    border: 1.5px dashed var(--ink-faint);
  }
  .t {
    display: grid;
    min-width: 0;
    line-height: 1.3;
    overflow-wrap: break-word;
  }
  .t b {
    font-weight: 560;
  }
  small {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .a {
    text-align: right;
    font-weight: 600;
  }
</style>
