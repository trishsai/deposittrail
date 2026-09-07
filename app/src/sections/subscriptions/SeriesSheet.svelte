<script lang="ts">
  // One repeating charge: every payment found, why it was detected, and the owner's call.
  import type { RecordRef } from '../../lib/api/types';
  import Sources from '../../lib/evidence/Sources.svelte';
  import { openDrill, openRef, surface } from '../../lib/evidence/open';
  import { day, money, percent, words } from '../../lib/format';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import Marks from './Marks.svelte';
  import RenewalSheet from './RenewalSheet.svelte';
  import { cadence } from './words';

  let { ref }: { ref: RecordRef } = $props();
  const q = query('recurring_get', () => (app.business ? { business_id: app.business.id, id: ref.id } : null));
  const d = $derived(q.data);
  const s = $derived(d?.summary);
  const asOf = $derived(app.business?.as_of_date ?? undefined);
</script>

<SheetFrame
  size="medium"
  ready={!!d || !!q.error}
  title={s?.name ?? 'Repeating charge'}
  sub={s
    ? `${cadence[s.cadence]}. Last charged ${day(s.last_seen_on, asOf)}${s.next_expected_on ? `, next expected ${day(s.next_expected_on, asOf)} (estimate)` : ''}.`
    : ''}
>
  {#snippet lead()}
    {#if s}
      <div class="pair">
        <div><span>Last charge</span><b class="num">{money(s.last)}</b></div>
        {#if s.previous && s.change_ppm}<div>
            <span>Before the change</span><b class="num">{money(s.previous)}</b><small>
              {s.change_ppm > 0 ? 'Up' : 'Down'}
              {percent(Math.abs(s.change_ppm), 0)}
            </small>
          </div>{/if}
        {#if s.cadence !== 'monthly'}<div>
            <span>As a monthly figure</span><b class="num">{money(s.monthly_equivalent)}</b>
          </div>{/if}
        <div><span>Charged so far</span><b class="num">{money(s.charged_total)}</b></div>
      </div>
    {/if}
  {/snippet}
  {#if d && s}
    <section class="well">
      <Marks series={s} />
    </section>
    <section class="well">
      <h2>Payments found</h2>
      {#each d.occurrences as o (o.ref.id)}
        <button class="line row" onclick={(e) => openRef(e.currentTarget, o.ref, o.description)}>
          <span>
            <span class="when num">{day(o.date ?? '', asOf)}</span>{o.description}
            {#if o.sources.length}<small><Sources sources={o.sources} max={1} /></small>{/if}
          </span>
          <b class="num">{money(o.amount)}</b>
        </button>
      {/each}
    </section>
    <section class="well">
      <h2>Why it is listed</h2>
      <p class="note">{words(d.detection_reason, asOf)}</p>
      {#if d.merchant_names.length > 1}<p class="note">Appears on statements as {d.merchant_names.join(', ')}.</p>{/if}
      <p class="note">The records show payments only, not whether the service is used.</p>
      <h2 class="gap">Contract</h2>
      <p class="note">
        {d.contract_renews_on ? `Renews ${day(d.contract_renews_on, asOf)}.` : 'No renewal date recorded.'}
        {d.note ?? ''}
      </p>
    </section>
  {:else if q.error}<p class="problem" role="alert">{q.error.message}</p>{/if}
  {#snippet footer()}
    {#if s}
      <Button onclick={(e) => openDrill(surface(e), s.drill, s.name)}>Open as rows</Button>
      <Button
        tone="dark"
        onclick={(e) => openLayer(surface(e), RenewalSheet as never, { seriesId: ref.id }, 'Add a renewal date')}
      >
        {d?.contract_renews_on ? 'Change renewal date' : 'Add renewal date'}
      </Button>
    {/if}
  {/snippet}
</SheetFrame>

<style>
  .pair {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 40px;
    margin-top: 14px;
  }
  .pair span,
  .pair small {
    display: block;
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  .pair b {
    font-size: var(--t-big);
    font-weight: 600;
    letter-spacing: -0.04em;
  }
  .gap {
    margin-top: 16px;
  }
  .when {
    display: inline-block;
    width: 72px;
    color: var(--ink-3);
  }
  .row {
    width: 100%;
  }
</style>
