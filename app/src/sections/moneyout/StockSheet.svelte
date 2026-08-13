<script lang="ts">
  // Supplier prices by product, and stock cover, only from what was imported.
  import { openDrill } from '../../lib/evidence/open';
  import { day, money, percent, quantity, unitPrice, words } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import Missing from '../../lib/ui/Missing.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  let _: { close?: () => void } = $props();
  const business_id = app.business!.id,
    currency = app.business!.currency;
  const impact = query('product_impact', () => ({ business_id }));
  const reorder = query('reorder_view', () => ({ business_id }));
</script>

<SheetFrame
  ready={!!(impact.data || impact.error) && !!(reorder.data || reorder.error)}
  title="Stock and products"
  sub="How supplier prices reach what you make, and what may need reordering."
>
  <section class="well">
    <h2>Price changes by product</h2>
    {#if impact.data?.state === 'not_available'}<Missing reason={impact.data.reason} needs={impact.data.needs} />
    {:else if impact.error}<p role="alert">{impact.error.message}</p>
    {:else if impact.data}
      <table>
        <thead>
          <tr>
            <th>Product</th><th class="r">Before</th><th class="r">Now</th><th class="r">Change</th><th class="r">
              Estimated per month
            </th>
          </tr>
        </thead>
        <tbody>
          {#each impact.data.data as p (p.product.id)}<tr>
              <th scope="row">
                <button class="link" onclick={(e) => openDrill(e.currentTarget.closest('tr')!, p.drill, p.name)}>
                  {p.name}
                </button>
              </th>
              <td class="r num">{unitPrice(p.previous_unit_cost_micro, currency)}</td>
              <td class="r num">
                {unitPrice(p.current_unit_cost_micro, currency)}
                <span class="dim">{p.base_unit === 'each' ? 'each' : `per ${p.base_unit}`}</span>
              </td>
              <td class="r num">{p.change_ppm > 0 ? '+' : ''}{percent(p.change_ppm, 1)}</td>
              <td class="r num">{p.monthly_impact ? money(p.monthly_impact) : 'Unknown'}</td>
            </tr>{/each}
        </tbody>
      </table>
      {#if !impact.data.data.length}<p class="dim">No supplier price has changed.</p>{/if}
    {/if}
  </section>
  <section class="well">
    <h2>Reorder view</h2>
    {#if reorder.data?.state === 'not_available'}<Missing reason={reorder.data.reason} needs={reorder.data.needs} />
    {:else if reorder.error}<p role="alert">{reorder.error.message}</p>
    {:else if reorder.data}
      <table>
        <thead>
          <tr>
            <th>Product</th><th class="r">On hand</th><th class="r">Weeks of cover</th><th class="r">Estimated cost</th>
          </tr>
        </thead>
        <tbody>
          {#each reorder.data.data as r (r.product.id)}<tr>
              <th scope="row">{r.name}<br /><span class="dim">{words(r.basis)}</span></th>
              <td class="r num">
                {quantity(r.on_hand_micro)}
                {r.unit}<br /><span class="dim">counted {day(r.counted_on)}</span>
              </td>
              <td class="r num">{r.weeks_of_cover_ppm == null ? 'Unknown' : quantity(r.weeks_of_cover_ppm)}</td>
              <td class="r num">{r.estimated_cost ? money(r.estimated_cost) : 'Unknown'}</td>
            </tr>{/each}
        </tbody>
      </table>
    {/if}
  </section>
</SheetFrame>
