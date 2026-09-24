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
  const amount = (micro: number, unit: string) => (unit === 'each' ? quantity(micro) : `${quantity(micro)} ${unit}`);
  const signed = (micro: number) => (micro > 0 ? '+' : micro < 0 ? '−' : '') + unitPrice(Math.abs(micro), currency, 4);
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
        {#each impact.data.data as p (p.product.id + p.base_unit + p.previous_unit_cost_micro)}<tbody class="group">
            <tr>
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
            </tr>
            {#if p.used_in.length}
              <tr class="used"><td colspan="5"><span class="dim">Cost of this in each item sold</span></td></tr>
              {#each p.used_in as u (u.item.id)}<tr class="used">
                  <th scope="row">
                    {u.name}
                    <span class="dim num">takes {amount(u.quantity_micro, u.unit)}</span>
                  </th>
                  {#if u.previous_cost_micro != null && u.current_cost_micro != null && u.difference_micro != null}
                    <td class="r num">{unitPrice(u.previous_cost_micro, currency, 4)}</td>
                    <td class="r num">{unitPrice(u.current_cost_micro, currency, 4)}</td>
                    <td class="r num">{signed(u.difference_micro)}</td>
                    <td></td>
                  {:else}
                    <td class="r" colspan="4"><span class="dim">The bill has no price per {u.unit}</span></td>
                  {/if}
                </tr>{/each}
            {/if}
          </tbody>{/each}
      </table>
      {#if !impact.data.data.length}<p class="dim">No supplier price has changed.</p>{/if}
    {/if}
  </section>
  <section class="well">
    <h2>Reorder view</h2>
    {#if reorder.data?.state === 'not_available'}<Missing reason={reorder.data.reason} needs={reorder.data.needs} />
    {:else if reorder.error}<p role="alert">{reorder.error.message}</p>
    {:else if reorder.data}
      <p class="dim">
        A suggested order brings you back to 4 weeks of stock. When you bought far more than your sales explain, weekly
        use goes by what you bought: the rest may be wholesale orders, waste or stock you built up.
      </p>
      <table>
        <thead>
          <tr>
            <th>Product</th><th class="r">On hand</th><th class="r">Weekly use</th><th class="r">Weeks of cover</th><th
              class="r"
            >
              Suggested order
            </th><th class="r">Estimated cost</th>
          </tr>
        </thead>
        {#each reorder.data.data as r (r.product.id)}<tbody class="group">
            <tr>
              <th scope="row">{r.name}</th>
              <td class="r num">{amount(r.on_hand_micro, r.unit)}</td>
              <td class="r num">
                {r.weekly_usage_micro == null ? 'Unknown' : amount(r.weekly_usage_micro, r.unit)}
              </td>
              <td class="r num">{r.weeks_of_cover_ppm == null ? 'Unknown' : quantity(r.weeks_of_cover_ppm)}</td>
              <td class="r num">
                {r.suggested_quantity_micro == null ? 'Unknown' : amount(r.suggested_quantity_micro, r.unit)}
              </td>
              <td class="r num">{r.estimated_cost ? money(r.estimated_cost) : 'Unknown'}</td>
            </tr>
            <tr class="basis"><td colspan="6"><span class="dim">{words(r.basis)}</span></td></tr>
          </tbody>{/each}
      </table>
    {/if}
  </section>
</SheetFrame>

<style>
  /* One block for each product: what hangs under it shares its columns and has no rules of its own. */
  .group > tr > * {
    border-bottom: 0;
  }
  .group + .group > tr:first-child > * {
    border-top: 1px solid var(--line);
  }
  .group > tr:is(.used, .basis) > * {
    padding-block: 0 4px;
  }
  .group > tr:has(+ .basis) > * {
    padding-bottom: 2px;
  }
  .group > tr.basis > * {
    padding-bottom: 12px;
    text-wrap: pretty;
  }
  .used > th {
    padding-left: 12px;
  }
  .used > * {
    color: var(--ink-2);
    font-size: var(--t-label);
  }
</style>
