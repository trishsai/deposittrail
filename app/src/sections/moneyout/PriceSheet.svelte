<script lang="ts">
  // Old pack beside new pack, the price per unit, and the arithmetic.
  import type { PriceChange } from '../../lib/api/types';
  import { openDrill, openRef } from '../../lib/evidence/open';
  import { money, percent, quantity, unitPrice, words } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  let { change }: { change: PriceChange; close?: () => void } = $props();
  const currency = app.business!.currency;
  const sizes = $derived.by(() => {
    const a = change.previous_pack_micro ?? 0,
      b = change.current_pack_micro ?? 0,
      top = Math.max(a, b) || 1;
    return [a, b].map((v) => (v ? 150 * Math.sqrt(v / top) : 150));
  });
  const packs = $derived([
    { when: 'Before', pack: change.previous_pack_micro, price: change.previous_unit_micro },
    { when: 'Now', pack: change.current_pack_micro, price: change.current_unit_micro },
  ]);
</script>

<SheetFrame
  size="medium"
  title={change.hidden_by_pack_change
    ? `${change.description}: the pack got smaller`
    : `${change.description} costs more`}
  figure="+{percent(change.change_ppm)}"
  sub="{change.base_unit === 'each' ? 'For each one' : `Per ${change.base_unit}`}, from {change.vendor_name.replace(
    /\.$/,
    '',
  )}.{change.hidden_by_pack_change ? ' The price on the bill looked the same.' : ''}"
>
  <div class="bags">
    {#each packs as p, i (p.when)}<figure>
        <div class={['bag', i && 'now']} style:width="{sizes[i]! * 0.82}px" style:height="{sizes[i]}px">
          <span>{p.pack ? `${quantity(p.pack)} ${change.base_unit}` : p.when}</span>
        </div>
        <figcaption>
          <small>{p.when}</small>
          <b class="num">{unitPrice(p.price, currency)}</b>
          <small>{change.base_unit === 'each' ? 'each' : `per ${change.base_unit}`}</small>
        </figcaption>
      </figure>{/each}
  </div>
  <section class="well">
    <h2>The arithmetic</h2>
    <table>
      <thead>
        <tr><th></th><th class="r">Before</th><th class="r">Now</th><th class="r">Change</th></tr>
      </thead>
      <tbody>
        {#if change.previous_pack_micro && change.current_pack_micro}<tr>
            <th scope="row">Pack size</th>
            {#each packs as p (p.when)}<td class="r num">{quantity(p.pack!)} {change.base_unit}</td>{/each}
            <td class="r"></td>
          </tr>{/if}
        <tr>
          <th scope="row">{change.base_unit === 'each' ? 'Price each' : `Price per ${change.base_unit}`}</th>
          {#each packs as p (p.when)}<td class="r num">{unitPrice(p.price, currency)}</td>{/each}
          <td class="r num">+{percent(change.change_ppm)}</td>
        </tr>
      </tbody>
    </table>
    <p class="note">{words(change.calculation, app.business?.as_of_date ?? undefined)}</p>
    {#if change.monthly_impact}<p>
        Estimated extra cost each month at the recent buying rate: <b class="num">{money(change.monthly_impact)}</b>. An
        estimate, not a bill.
      </p>{/if}
  </section>
  {#snippet footer()}
    <Button onclick={(e) => openRef(e.currentTarget, change.latest_bill, 'Latest bill')}>Latest bill</Button>
    <Button tone="dark" onclick={(e) => openDrill(e.currentTarget, change.drill, change.description)}>
      All bills behind it
    </Button>
  {/snippet}
</SheetFrame>

<style>
  .bags {
    display: flex;
    justify-content: center;
    align-items: flex-end;
    flex-wrap: wrap;
    gap: 64px;
    margin: 4px 0 20px;
  }
  figure {
    margin: 0;
    display: grid;
    justify-items: center;
    gap: 10px;
  }
  .bag {
    display: grid;
    place-items: center;
    border-radius: 30% 30% 20% 20% / 16% 16% 12% 12%;
    color: var(--on-mat);
    font: 360 var(--t-title) var(--serif);
    text-align: center;
    box-shadow: var(--sh-card);
    background: linear-gradient(155deg, var(--gold-1), var(--gold-3));
    clip-path: polygon(14% 0, 86% 0, 78% 10%, 100% 24%, 96% 100%, 4% 100%, 0 24%, 22% 10%);
  }
  .now {
    background: linear-gradient(155deg, var(--tide-1), var(--tide-d));
  }
  figcaption {
    display: grid;
    justify-items: center;
    line-height: 1.2;
  }
  figcaption b {
    font-size: var(--t-figure);
    font-weight: 600;
    letter-spacing: -0.03em;
  }
  small {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  p {
    margin-top: 10px;
  }
</style>
