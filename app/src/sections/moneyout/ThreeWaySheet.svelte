<script lang="ts">
  // What was ordered, what arrived and what was billed.
  import Sources from '../../lib/evidence/Sources.svelte';
  import { openRef } from '../../lib/evidence/open';
  import { money, quantity, unitPrice } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Missing from '../../lib/ui/Missing.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  let { billId }: { billId: number; close?: () => void } = $props();
  const business_id = app.business!.id,
    currency = app.business!.currency;
  const q = query('bill_three_way', () => ({ business_id, bill_id: billId }));
  const d = $derived(q.data?.state === 'ok' ? q.data.data : null);
  const n = (v: number | null) => (v == null ? 'None' : quantity(v));
</script>

<SheetFrame
  ready={!!q.data || !!q.error}
  title={d ? `${d.bill.vendor_name}: order, delivery and bill` : 'Order, delivery and bill'}
  figure={d ? money(d.total_difference) : ''}
  sub={d ? 'Difference between what was billed and what was agreed or received.' : ''}
>
  {#if q.data?.state === 'not_available'}<Missing reason={q.data.reason} needs={q.data.needs} />
  {:else if q.error}<p role="alert">{q.error.message}</p>
  {:else if d}
    <div class="well">
      <table>
        <thead>
          <tr>
            <th>Item</th><th class="r">Ordered</th><th class="r">Received</th><th class="r">Billed</th><th class="r">
              Order price
            </th><th class="r">Bill price</th>
          </tr>
        </thead>
        <tbody>
          {#each d.lines as l, i (i)}<tr>
              <th scope="row">
                {l.description}
                {#each l.differences as x (x.kind)}<br /><span class="diff">
                    {x.text}{x.amount ? ` ${money(x.amount)}` : ''}
                  </span>{/each}
                {#if l.sources.length}<br /><Sources sources={l.sources} max={1} />{/if}
              </th>
              <td class="r num">{n(l.ordered_qty_micro)}</td>
              <td class="r num">{n(l.received_qty_micro)}</td>
              <td class="r num">{n(l.billed_qty_micro)}</td>
              <td class="r num">
                {l.po_unit_price_micro == null ? 'None' : unitPrice(l.po_unit_price_micro, currency)}
              </td>
              <td class="r num">
                {l.bill_unit_price_micro == null ? 'None' : unitPrice(l.bill_unit_price_micro, currency)}
              </td>
            </tr>{/each}
        </tbody>
      </table>
    </div>
  {/if}
  {#snippet footer()}
    {#if d}<Button tone="dark" onclick={(e) => openRef(e.currentTarget, d.bill.ref, d.bill.number ?? 'Bill')}>
        Open the bill
      </Button>{/if}
  {/snippet}
</SheetFrame>

<style>
  .diff {
    color: var(--st-unsure);
    font-size: var(--t-label);
    font-weight: 600;
  }
</style>
