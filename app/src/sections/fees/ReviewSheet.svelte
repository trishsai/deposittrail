<script lang="ts">
  // A preview of the fee review, from the same figures the export is built from.
  import { call, isTauri, pickSavePath, revealFile } from '../../lib/api/client';
  import type { ExportResult, PeriodKind } from '../../lib/api/types';
  import { day, money, plural } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import { per100 } from './words';

  let { processorId, period }: { processorId: number | null; period: PeriodKind } = $props();
  const scope = () =>
    app.business ? { business_id: app.business.id, processor_id: processorId, period: { kind: period } } : null;
  const overview = query('fees_overview', scope);
  const comps = query('fees_components', scope);
  const fresh = query('fees_new_names', scope);
  const rises = query('fees_unusual_increases', scope);
  const contract = query('fees_contract_compare', scope);
  const d = $derived(overview.data?.state === 'ok' ? overview.data.data : null);
  const c = $derived(contract.data?.state === 'ok' ? contract.data.data : null);
  const who = $derived(
    processorId ? (d?.by_processor.find((p) => p.processor.id === processorId)?.processor.name ?? '') : '',
  );

  let format = $state<string>('html'),
    busy = $state(false),
    done = $state.raw<ExportResult | null>(null);
  async function save() {
    const s = scope();
    if (!s) return;
    busy = true;
    try {
      let dest_path: string | null = null;
      if (isTauri) {
        dest_path = await pickSavePath(`fee-review.${format}`);
        if (!dest_path) return;
      }
      done = await call('fees_review_export', { ...s, format: format as 'html' | 'csv', dest_path });
      say(`Fee review saved as ${done.file_name}.`);
    } catch (e) {
      problem(e);
    } finally {
      busy = false;
    }
  }
</script>

<SheetFrame
  size="medium"
  ready={!!overview.data}
  title="Fee review{who ? ` for ${who}` : ''}"
  sub="To discuss with your processor. The app saves the file; you decide where it goes."
>
  {#if d}
    <div class="doc well">
      <p class="note">{app.business?.name}, {d.period.label}</p>
      <div class="line">
        <span>Effective rate, per $100 of card sales</span>
        <b class="num">{d.rate_ppm == null ? 'No card sales' : per100(d.rate_ppm, d.total_fees.currency)}</b>
      </div>
      <div class="line"><span>Fees charged</span><b class="num">{money(d.total_fees)}</b></div>
      <div class="line"><span>Card sales</span><b class="num">{money(d.card_volume)}</b></div>
      <p class="note def">{d.definition}</p>
      <h2>By kind of fee</h2>
      {#each comps.data ?? [] as k (k.kind)}
        <div class="line">
          <span>{k.label}<small>{plural(k.count, 'charge')}: {k.original_names.join(', ')}</small></span>
          <b class="num">{money(k.amount)}</b>
        </div>
      {/each}
      {#if fresh.data?.length || rises.data?.length}
        <h2>Questions to raise</h2>
        {#each fresh.data ?? [] as n (n.processor.id + n.name)}
          <div class="line">
            <span>
              {n.name}<small>
                New from {n.processor.name}, first seen {day(n.first_seen, app.business?.as_of_date ?? undefined)}
              </small>
            </span>
            <b class="num">{money(n.amount_to_date)}</b>
          </div>
        {/each}
        {#each rises.data ?? [] as n (n.processor.id + n.name)}
          <div class="line">
            <span>{n.name}<small>{n.rule}</small></span><b class="num">{money(n.current)}</b>
          </div>
        {/each}
      {/if}
      {#if c}
        <h2>Against the agreed rates, {c.processor.name}</h2>
        {#each c.lines as l (l.label)}
          <div class="line">
            <span>{l.label}<small>{l.calculation}</small></span>
            <b class="num">{money(l.difference, { sign: true })}</b>
          </div>
        {/each}
      {/if}
    </div>
  {:else if overview.data?.state === 'not_available'}<p>{overview.data.reason}</p>{/if}
  {#snippet footer()}
    {#if done}
      <p class="note saved">
        Saved {done.file_name}{done.rows == null ? '' : `, ${plural(done.rows, 'fee row')}`} to {done.path}
      </p>
      {#if isTauri}<Button onclick={() => revealFile(done!.path).catch(problem)}>Show in folder</Button>{/if}
    {/if}
    <Segmented
      size="s"
      label="File type"
      options={[
        { id: 'html', label: 'Printable page' },
        { id: 'csv', label: 'Spreadsheet (CSV)' },
      ]}
      bind:value={format}
    />
    <Button tone="dark" {busy} disabled={!d} onclick={save}>Save review</Button>
  {/snippet}
</SheetFrame>

<style>
  h2 {
    margin-top: 24px;
  }
  .def {
    margin-top: 10px;
  }
  .saved {
    margin-right: auto;
    overflow-wrap: anywhere;
    min-width: 0;
    flex: 1;
  }
</style>
