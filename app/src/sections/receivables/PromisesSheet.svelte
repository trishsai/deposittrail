<script lang="ts">
  import type { Promise as PayPromise } from '../../lib/api/types';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import PromiseList from './PromiseList.svelte';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { customer } from './patterns';
  let _: { close?: () => void } = $props();
  const business_id = app.business!.id;
  const q = query('customers_list', () => ({ business_id }));
  let promises = $state.raw<PayPromise[]>([]),
    names = $state.raw<Record<number, string>>({}),
    ready = $state(false);
  $effect(() => {
    const rows = q.data?.rows.slice(0, 60);
    const version = app.version;
    if (!rows) return;
    void Promise.all(rows.map((c) => customer(business_id, c.ref.id, version))).then((all) => {
      names = Object.fromEntries(all.map((c) => [c.summary.ref.id, c.summary.name]));
      promises = all.flatMap((c) => c.promises).sort((a, b) => b.promised_on.localeCompare(a.promised_on));
      ready = true;
    });
  });
</script>

<SheetFrame
  size="small"
  {ready}
  title="Promises to pay"
  sub="What customers said they would pay and whether it arrived."
>
  {#if promises.length}<div class="well"><PromiseList {promises} {names} /></div>
  {:else if ready}<p class="well">
      No promises recorded. Open an invoice to record one when a customer gives a date.
    </p>{/if}
</SheetFrame>
