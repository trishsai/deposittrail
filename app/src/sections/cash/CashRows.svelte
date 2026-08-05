<script lang="ts">
  // Money in and out, item by item. Known amounts are solid; estimates are outlined and say so.
  import type { CashItem } from '../../lib/api/types';
  import { openDrill, openRef } from '../../lib/evidence/open';
  import { day, money, weekday } from '../../lib/format';
  import { payoutTitle } from '../../lib/ui/route';
  import Pill from '../../lib/ui/Pill.svelte';
  let { items }: { items: CashItem[] } = $props();
  const days = $derived.by(() => {
    const by = new Map<string, CashItem[]>();
    for (const i of items) by.set(i.date, [...(by.get(i.date) ?? []), i]);
    return [...by.entries()];
  });
  function open(el: HTMLElement, i: CashItem) {
    if (i.ref && (i.ref.kind === 'vendor_bill' || i.ref.kind === 'invoice'))
      void openRef(el, i.ref, payoutTitle(i.label));
    else if (i.drill) void openDrill(el, i.drill, payoutTitle(i.label));
    else if (i.ref) void openRef(el, i.ref, payoutTitle(i.label));
  }
</script>

{#each days as [date, list] (date)}
  <h3>{weekday(date)}, {day(date)}</h3>
  <ul>
    {#each list as i, n (n)}<li>
        <button class={['it', i.certainty]} disabled={!i.drill && !i.ref} onclick={(e) => open(e.currentTarget, i)}>
          <span class="t">
            <b>{payoutTitle(i.label)}</b>
            <small>{i.basis}</small>
          </span>
          {#if i.certainty === 'estimate'}<Pill tone="unsure" icon="gap" label="Estimate" />{:else}<Pill
              tone="ok"
              icon="check"
              label="Confirmed"
            />{/if}
          <span class="a num">{money(i.amount, { sign: true })}</span>
        </button>
      </li>{/each}
  </ul>
{/each}

<style>
  h3 {
    font-size: var(--t-label);
    font-weight: 600;
    margin: 14px 0 6px;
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
