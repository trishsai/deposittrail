<script lang="ts">
  // Expected against charged, with the working for each line and the rows behind it.
  import type { PeriodKind, ProcessorFeeSummary } from '../../lib/api/types';
  import { openDrill, surface } from '../../lib/evidence/open';
  import { money } from '../../lib/format';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Surface from '../../lib/ui/Surface.svelte';
  import ContractSheet from './ContractSheet.svelte';

  let {
    processorId,
    processors,
    period,
  }: { processorId: number; processors: ProcessorFeeSummary[]; period: PeriodKind } = $props();
  const q = query('fees_contract_compare', () =>
    app.business ? { business_id: app.business.id, processor_id: processorId, period: { kind: period } } : null,
  );
  const c = $derived(q.data?.state === 'ok' ? q.data.data : null);
  const over = (minor: number, currency: string) =>
    minor === 0 ? 'as agreed' : `${money({ minor: Math.abs(minor), currency })} ${minor > 0 ? 'over' : 'under'}`;
</script>

<Surface
  title={c ? `${c.processor.name}: charged ${over(c.difference.minor, c.difference.currency)}` : 'Contract check'}
  sub={c ? `${c.period.label}. Your agreed rates applied to your own card sales.` : ''}
>
  {#snippet lead()}
    {#if c}
      <div class="pair">
        <div><span>Agreed rates say</span><b class="num">{money(c.expected)}</b></div>
        <div><span>Actually charged</span><b class="num">{money(c.observed)}</b></div>
        <div><span>Difference</span><b class="num">{money(c.difference, { sign: true })}</b></div>
      </div>
    {/if}
  {/snippet}
  {#if c}
    <h2>How it adds up</h2>
    {#each c.lines as l (l.label)}
      <div class="row">
        <div>
          <b>{l.label}</b>
          <p class="note">{l.calculation}</p>
          {#if l.certainty === 'estimate'}<p class="note">Estimate</p>{/if}
        </div>
        <dl class="num">
          <dt>Agreed</dt>
          <dd>{money(l.expected)}</dd>
          <dt>Charged</dt>
          <dd>{money(l.observed)}</dd>
          <dt>Difference</dt>
          <dd><b>{money(l.difference, { sign: true })}</b></dd>
        </dl>
        <Button size="s" onclick={(e) => openDrill(surface(e, '.row'), l.drill, l.label)}>Open rows</Button>
      </div>
    {/each}
    {#if c.uncertainties.length}
      <h2 class="gap">What is not certain</h2>
      {#each c.uncertainties as u (u)}<p class="note">{u}</p>{/each}
    {/if}
  {:else if q.data?.state === 'not_available'}
    <p>{q.data.reason}</p>
  {:else if q.error}<p class="problem" role="alert">{q.error.message}</p>{/if}
  {#snippet footer()}
    <Button
      tone="dark"
      onclick={(e) => openLayer(surface(e), ContractSheet as never, { processorId, processors }, 'Contract rates')}
    >
      Edit agreed rates
    </Button>
  {/snippet}
</Surface>

<style>
  .pair {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 40px;
    margin-top: 16px;
  }
  .pair span {
    display: block;
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  .pair b {
    font-size: 2rem;
    font-weight: 600;
    letter-spacing: -0.04em;
  }
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 20px;
    padding: 14px 0;
    box-shadow: inset 0 -1px 0 var(--line);
  }
  dl {
    display: grid;
    grid-template-columns: auto auto;
    gap: 0 14px;
    margin: 0;
    font-size: var(--t-label);
  }
  dt {
    color: var(--ink-3);
  }
  dd {
    margin: 0;
    text-align: right;
  }
  .gap {
    margin-top: 22px;
  }
</style>
