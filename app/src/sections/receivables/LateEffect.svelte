<script lang="ts">
  // What a later payment would do to cash, worked out by the engine.
  import { call } from '../../lib/api/client';
  import type { Avail, ScenarioResult } from '../../lib/api/types';
  import { day, money } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import { problem } from '../../lib/state/toast.svelte';
  let { customerId, name }: { customerId: number; name: string } = $props();
  const business_id = app.business!.id;
  let days = $state(0),
    result = $state.raw<Avail<ScenarioResult> | null>(null),
    turn = 0;
  $effect(() => {
    void [customerId, app.version];
    const mine = ++turn;
    const d = days;
    if (!d) return void (result = null);
    const t = setTimeout(
      () =>
        call('late_payment_effect', { business_id, customer_id: customerId, delay_days: d })
          .then((r) => mine === turn && (result = r))
          .catch(problem),
      60,
    );
    return () => clearTimeout(t);
  });
  $effect(() => {
    void customerId;
    days = 0;
  });
  const s = $derived(result?.state === 'ok' ? result.data : null);
</script>

<label class="lbl">
  {days ? `If ${name} pays ${days} days later than expected` : `Drag to see what paying late would do`}
  <input class="slide" type="range" min="0" max="60" bind:value={days} />
</label>
<p aria-live="polite">
  {#if result?.state === 'not_available'}{result.reason}
  {:else if s}
    Without estimated money the balance would be lowest at
    <b class="num">{money(s.scenario.lowest_low.low)}</b> on {day(s.scenario.lowest_low.date)},
    {#if s.scenario.lowest_low.low.minor === s.baseline.lowest_low.low.minor}the same as if paid as expected.
    {:else}against <span class="num">{money(s.baseline.lowest_low.low)}</span> if paid as expected.{/if}
    {#if s.drivers[0]}{const e = $derived(s.drivers[0].effect)}The lowest expected balance {e.minor
        ? `${e.minor < 0 ? 'drops' : 'rises'} by ${money({ ...e, minor: Math.abs(e.minor) })}`
        : 'does not change'}.{/if}
  {/if}
</p>

<style>
  p {
    font-size: var(--t-label);
    color: var(--ink-2);
    line-height: 1.35;
    min-height: 2.7em;
    margin: 4px 0 0;
  }
  b {
    color: var(--ink);
  }
</style>
