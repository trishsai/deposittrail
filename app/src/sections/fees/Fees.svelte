<script lang="ts">
  import { fade } from 'svelte/transition';
  import { call } from '../../lib/api/client';
  import type { FeeComponent, FeeKind, PeriodKind } from '../../lib/api/types';
  import { openDrill, surface } from '../../lib/evidence/open';
  import { day, money, plural, percent } from '../../lib/format';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { nav } from '../../lib/stage/navigate.svelte';
  import { stage } from '../../lib/stage/geometry.svelte';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import FineBars from '../../lib/ui/FineBars.svelte';
  import Missing from '../../lib/ui/Missing.svelte';
  import Orb from '../../lib/ui/Orb.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import Slabs, { slabWidth } from '../../lib/ui/Slabs.svelte';
  import CompareSheet from './CompareSheet.svelte';
  import ContractSheet from './ContractSheet.svelte';
  import OffersSheet from './OffersSheet.svelte';
  import ReviewSheet from './ReviewSheet.svelte';
  import { per100, periods, shortName } from './words';
  import { edges } from '../../lib/design/edges';

  const intent = nav.intent as { processor_id?: number } | null;
  let processor = $state(String(intent?.processor_id ?? 0)),
    period = $state<string>('month'),
    picked = $state<FeeKind | null>(null);
  const business = $derived(app.business?.id);
  const scope = () =>
    business
      ? {
          business_id: business,
          processor_id: Number(processor) || null,
          period: { kind: period as PeriodKind },
        }
      : null;
  const overview = query('fees_overview', scope);
  const comps = query('fees_components', scope);
  // Processors are listed from the whole history, so a quiet month never removes a pill.
  const all = query('fees_overview', () => (business ? { business_id: business, period: { kind: 'all' } } : null));
  // What to watch does not depend on the period on show.
  const watch = () =>
    business
      ? { business_id: business, processor_id: Number(processor) || null, period: { kind: 'last90' as const } }
      : null;
  const fresh = query('fees_new_names', watch);
  const rises = query('fees_unusual_increases', watch);
  const contract = query('fees_contract_compare', scope);
  const offers = query('fees_offers_list', () => (business ? { business_id: business } : null));
  const estimates = query('fees_offers_compare', () => {
    const s = scope(),
      ids = (offers.data ?? []).flatMap((o) => (o.id == null ? [] : [o.id]));
    return s && ids.length ? { ...s, offer_ids: ids } : null;
  });

  const d = $derived(overview.data?.state === 'ok' ? overview.data.data : null);
  const missing = $derived(overview.data?.state === 'not_available' ? overview.data : null);
  const processors = $derived(all.data?.state === 'ok' ? all.data.data.by_processor : []);
  const currency = $derived(d?.total_fees.currency ?? 'USD');
  const parts = $derived((comps.data ?? []).filter((c) => c.amount.minor > 0));
  const newNames = $derived(new Set((fresh.data ?? []).map((n) => n.name)));
  const slabs = $derived(
    parts.map((c) => ({
      id: c.kind,
      name: c.label,
      figure: money(c.amount),
      per100: c.rate_ppm == null ? money(c.amount) : per100(c.rate_ppm, currency),
      share: c.share_ppm,
      fresh: c.original_names.some((n) => newNames.has(n)),
    })),
  );
  const sel = {
    get at() {
      return parts.findIndex((c) => c.kind === picked);
    },
    set at(i: number) {
      picked = parts[i]?.kind ?? null;
    },
  };
  const one = $derived<FeeComponent | undefined>(parts[sel.at]);
  $effect(() => {
    if (picked && comps.data && !parts.some((c) => c.kind === picked)) picked = null;
  });

  // The chosen fee, month by month: the engine's own breakdown for each month on the chart.
  const series = $derived(d?.series ?? []);
  let history = $state.raw<{ key: string; rows: { rate: number; amount: string }[] } | null>(null);
  $effect(() => {
    const kind = picked,
      months = series,
      id = business,
      processor_id = Number(processor) || null;
    void app.version;
    if (!kind || !id) return;
    let live = true;
    Promise.all(
      months.map((m) =>
        call('fees_components', { business_id: id, processor_id, period: { kind: 'month', anchor: m.start } }),
      ),
    )
      .then((all) => {
        if (!live) return;
        history = {
          key: kind,
          rows: all.map((list) => {
            const c = list.find((x) => x.kind === kind);
            return { rate: c?.rate_ppm ?? 0, amount: c ? money(c.amount) : 'None' };
          }),
        };
      })
      .catch(problem);
    return () => (live = false);
  });
  const byKind = $derived(picked && history?.key === picked && history.rows.length === series.length ? history : null);
  const bars = $derived(
    series.map((p, i) => {
      const k = byKind?.rows[i];
      const rate = k ? k.rate : (p.rate_ppm ?? 0);
      return {
        id: p.start,
        label: p.label.slice(0, 3),
        value: rate,
        display: k
          ? k.amount
          : p.rate_ppm == null
            ? 'No card sales'
            : `${per100(p.rate_ppm, currency)}, ${money(p.fees, { whole: true })} in fees`,
        current: p.is_current,
      };
    }),
  );
  const axisRate = (n: number) => '$' + (n / 1e4).toFixed(n % 1e4 ? 2 : 0);

  const compare = $derived(contract.data?.state === 'ok' ? contract.data.data : null);
  const contractFor = $derived(Number(processor) || compare?.processor.id || processors.at(-1)?.processor.id || 0);
  const gap = $derived(compare?.difference.minor ?? 0);

  const watched = $derived([
    ...(fresh.data ?? []).map((n) => ({
      key: 'n' + n.processor.id + n.name,
      tag: 'New',
      title: n.name,
      who: shortName(n.processor.name),
      figure: money(n.amount_to_date),
      note: `First seen ${day(n.first_seen, app.business?.as_of_date ?? undefined)}, ${plural(n.occurrences, 'charge')}`,
      drill: n.drill,
    })),
    ...(rises.data ?? []).map((r) => ({
      key: 'r' + r.processor.id + r.name,
      tag: r.change_ppm == null ? 'Up' : `Up ${percent(r.change_ppm, 0)}`,
      title: r.name,
      who: shortName(r.processor.name),
      figure: money(r.current),
      note: r.rule,
      drill: r.drill,
    })),
  ]);

  const topRate = $derived(Math.max(1, ...(d?.by_processor.map((p) => p.rate_ppm ?? 0) ?? [])));
  const statementWidth = $derived(Math.max(220, Math.min(460, stage.w - slabWidth(stage.w) - 34 - 34 - 32 - 14)));
  const open = (e: Event, View: typeof CompareSheet, props: Record<string, unknown>, label: string) =>
    openLayer(surface(e, '.panel, button'), View, props, label);
  const sheetScope = () => ({ processorId: Number(processor) || null, period: period as PeriodKind });
  const openContract = (e: Event) =>
    open(e, ContractSheet as never, { processorId: contractFor, processors }, 'Contract rates');
  const openOffers = (e: Event) => open(e, OffersSheet as never, sheetScope(), 'Compare offers');
</script>

{#if d}
  <div
    class="focal"
    style:overflow="clip"
    style:height="{stage.shelfY}px"
    in:fade={{ duration: 260 }}
    out:fade={{ duration: 110 }}
  >
    {#if stage.w && slabs.length}<Slabs
        {slabs}
        bind:sel={sel.at}
        width={stage.w}
        height={stage.shelfY}
        top={78}
        onopen={(s, el) => {
          const c = parts.find((x) => x.kind === s.id);
          if (c) void openDrill(el, c.drill, c.label);
        }}
      />{/if}
  </div>
{/if}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="content"
  in:fade={{ duration: 260 }}
  out:fade={{ duration: 110 }}
  onkeydown={(e) => e.key === 'Escape' && (picked = null)}
>
  {#if d}
    <div class="say" style:width="{statementWidth}px" style:--fit="{statementWidth / 6.5}px">
      <h1>
        {#if d.rate_ppm == null}No card sales in this period{:else}You pay <span class="nw">
            {per100(d.rate_ppm, currency)}
          </span>
          of every <span class="nw">{money({ minor: 10000, currency }, { whole: true })}</span>{/if}
      </h1>
      <p>
        {d.period.label}.
        {#if d.rate_ppm != null && d.previous_rate_ppm != null}
          {#if d.rate_ppm === d.previous_rate_ppm}No change.{:else}{d.rate_ppm > d.previous_rate_ppm ? 'Up' : 'Down'} from
            {per100(d.previous_rate_ppm, currency)}.{/if}
        {/if}
      </p>
      <div class="acts">
        <Button size="s" tone="dark" onclick={(e) => open(e, ReviewSheet as never, sheetScope(), 'Fee review')}>
          Export fee review
        </Button>
        <Button size="s" onclick={(e) => openDrill(surface(e), d.fees_drill, 'Processor fees')}>
          {money(d.total_fees, { whole: true })} in fees
        </Button>
      </div>
    </div>

    <div class="band" style:top="{stage.shelfY + 14}px">
      <Segmented
        size="s"
        label="Processor"
        options={[
          { id: '0', label: 'All processors' },
          ...processors.map((p) => ({ id: String(p.processor.id), label: shortName(p.processor.name) })),
        ]}
        bind:value={processor}
      />
      <Segmented size="s" label="Period" options={periods} bind:value={period} />
    </div>

    <div class="bay" style:left="{stage.nestW + 12}px" style:top="{stage.shelfY + 56}px">
      <Panel class="rate" r={32}>
        <div class="rh">
          <div>
            <h2>{one ? one.label : 'Rate over time'}</h2>
            <p>
              {#if one}
                <button class="link" onclick={(e) => openDrill(surface(e, '.panel'), one.drill, one.label)}>
                  {money(one.amount)}, {plural(one.count, 'charge')}
                </button>{#if one.previous}, was {money(one.previous)}{/if}
                {#if one.original_names.length}, listed as {one.original_names.join(', ')}{/if}
              {:else}
                Out of every $100 of card sales, by month
              {/if}
            </p>
          </div>
          {#if one}<Button size="s" onclick={() => (picked = null)}>All fees</Button>{/if}
        </div>
        <div class="plot">
          {#if bars.length}<FineBars
              data={bars}
              format={axisRate}
              onselect={(b, el) => {
                const i = series.findIndex((p) => p.start === b.id),
                  p = series[i];
                if (p) void openDrill(el, p.drill, 'Fees, ' + p.label);
              }}
            />{/if}
        </div>
      </Panel>
    </div>

    <div class="nest" style:width="{stage.nestW - 14}px" style:height="{stage.nestH - 14}px">
      <Panel class="contract" shape="knob-tr" r={34} ring={9} fill="var(--well)" edge="none">
        <h2>Contract<br />check</h2>
        {#if compare}
          <p class="who">{shortName(compare.processor.name)}</p>
          <div class="cmp">
            <span>Agreed</span><b class="num">{money(compare.expected)}</b>
            <span>Charged</span><b class="num">{money(compare.observed)}</b>
          </div>
          <p class="verdict">
            {#if gap === 0}Charged as agreed{:else}<b class="num">
                {money({ minor: Math.abs(gap), currency: compare.difference.currency })}
              </b>
              {gap > 0 ? 'over' : 'under'} the agreed rates{/if}
          </p>
        {:else if contract.data?.state === 'not_available'}
          <p class="why">{contract.data.reason}</p>
          <div class="add"><Button size="s" onclick={openContract}>Add rates</Button></div>
        {/if}
      </Panel>
      <div class="kn">
        <Orb
          size={50}
          tone="dark"
          label={compare ? 'See the calculation' : 'Enter contract rates'}
          onclick={(e: MouseEvent) =>
            compare
              ? open(
                  e,
                  CompareSheet as never,
                  { processorId: compare.processor.id, processors, period: period as PeriodKind },
                  'Contract against charges',
                )
              : openContract(e)}
        />
      </div>
    </div>
  {:else if missing}
    <h1 class="statement">No fee figures yet</h1>
    <div class="gone"><Missing reason={missing.reason} needs={missing.needs} /></div>
  {:else if overview.error}
    <h1 class="statement">Fees could not be read</h1>
    <p class="gone">{overview.error.message}</p>
  {/if}
</div>

<div class="aside" {@attach edges} in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
  {#if d && fresh.settled && rises.settled && offers.settled}
    <Panel class="by" r={36} ring={7} fill="var(--well-2)" edge="none">
      <h2>By processor</h2>
      {#each d.by_processor as p (p.processor.id)}
        <button
          class={['pr', processor === String(p.processor.id) && 'on']}
          aria-pressed={processor === String(p.processor.id)}
          title="{p.processor.name}: {money(p.fees)} on {money(p.volume)} of card sales"
          onclick={() => (processor = processor === String(p.processor.id) ? '0' : String(p.processor.id))}
        >
          <span class="pn">{p.processor.name}</span>
          <small class="num">{money(p.fees, { whole: true })} in fees</small>
          <b class="num">{p.rate_ppm == null ? 'No sales' : per100(p.rate_ppm, currency)}</b>
          <i class="rb" aria-hidden="true" style:width="{((p.rate_ppm ?? 0) / topRate) * 100}%"></i>
        </button>
      {:else}<p class="quiet">No card fees in this period.</p>{/each}
    </Panel>

    <Panel class="watch" r={36} ring={7} fill="var(--well)" edge="none">
      <h2>Worth a question</h2>
      <p class="quiet">New fee names and unusual rises, last 90 days</p>
      <div class="list" {@attach edges}>
        {#each watched as w (w.key)}
          <button class="w" onclick={(e) => openDrill(surface(e), w.drill, w.title)}>
            <span class="tag">{w.tag}</span>
            <span class="wt"><b>{w.title}</b><small>{w.who}</small></span>
            <b class="num wf">{w.figure}</b>
            <span class="note">{w.note}</span>
          </button>
        {:else}<p class="quiet">
            {fresh.loading || rises.loading ? 'Reading the fee history.' : 'No new fee names and no unusual rises.'}
          </p>{/each}
      </div>
    </Panel>

    {#if parts.length && stage.h > 880}<Panel class="kinds" r={36} ring={7} fill="var(--well)" edge="none">
        <h2>Fee kinds</h2>
        {#each parts as c (c.kind)}
          <button
            class={['of', picked === c.kind && 'on']}
            aria-pressed={picked === c.kind}
            onclick={() => (picked = picked === c.kind ? null : c.kind)}
          >
            <span>{c.label}</span>
            <b class="num">{money(c.amount)}<small>{plural(c.count, 'charge')}</small></b>
          </button>
        {/each}
      </Panel>{/if}

    <Panel class="offers" r={36} ring={7} fill="var(--well-2)" edge="none">
      <div class="oh">
        <h2>Compare offers</h2>
        <Button size="s" onclick={openOffers}>{offers.data?.length ? 'Open worksheet' : 'Add a quote'}</Button>
      </div>
      {#if estimates.data?.state === 'ok' && offers.data?.length}
        {#each estimates.data.data.offers.slice(0, 3) as o (o.offer.id)}
          <button class="of" onclick={openOffers}>
            <span>{o.offer.name}</span>
            <b class="num">
              {money(o.estimated, { whole: true })}
              <small>
                {o.difference.minor === 0
                  ? 'same'
                  : `${money({ ...o.difference, minor: Math.abs(o.difference.minor) }, { whole: true })} ${o.difference.minor < 0 ? 'less' : 'more'}`}
              </small>
            </b>
          </button>
        {/each}
        <p class="quiet">Estimates on your own card sales</p>
      {:else}
        <p class="quiet">
          Enter a quote from another processor to see an estimate on your own card sales. No market rates are assumed.
        </p>
      {/if}
    </Panel>
  {/if}
</div>

<style>
  .say {
    position: absolute;
    left: var(--st-x);
    top: var(--st-say);
  }
  h1 {
    font-size: min(var(--t-display), 3.1rem, var(--fit, 3.1rem));
    font-weight: 600;
    letter-spacing: -0.036em;
    word-spacing: 0.05em;
    line-height: 1.02;
    text-wrap: balance;
  }
  .nw {
    white-space: nowrap;
  }
  .say p {
    margin-top: 10px;
    color: var(--ink-2);
    font-size: var(--t-lead);
    line-height: 1.35;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 14px;
  }
  .band {
    position: absolute;
    left: var(--st-edge);
    right: var(--st-edge);
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 8px 16px;
  }
  .bay :global(.rate) {
    height: 100%;
    padding: 18px 20px 14px;
    display: flex;
    flex-direction: column;
  }
  .rh {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
  }
  h2 {
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.025em;
    line-height: 1.22;
  }
  .rh p {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .link {
    color: var(--ink);
    font-weight: 600;
    text-decoration: underline;
    text-underline-offset: 3px;
    text-decoration-color: var(--ink-faint);
  }
  .plot {
    flex: 1;
    min-height: 90px;
    margin-top: 30px;
  }
  .nest :global(.contract) {
    height: 100%;
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
  }
  .nest h2 {
    font-size: var(--t-lead);
  }
  .who {
    color: var(--ink-3);
    font-size: var(--t-label);
    margin-top: 2px;
  }
  .cmp {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 1px 10px;
    margin-top: auto;
    align-items: baseline;
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  .cmp b {
    font-size: var(--t-lead);
    font-weight: 600;
    color: var(--ink);
    text-align: right;
  }
  .verdict {
    margin-top: 7px;
    padding-top: 7px;
    box-shadow: inset 0 1px 0 var(--line);
    font-size: var(--t-label);
    line-height: 1.3;
  }
  .why {
    font-size: var(--t-micro);
    color: var(--ink-2);
    margin-top: 10px;
    line-height: 1.35;
    overflow: auto;
  }
  .add {
    margin-top: auto;
  }
  .aside {
    grid-auto-rows: max-content;
    align-content: start;
    gap: 14px;
    overflow-y: auto;
    scrollbar-width: none;
  }
  .rb {
    grid-column: 1 / -1;
    height: 10px;
    margin-top: 5px;
    background: repeating-linear-gradient(90deg, var(--graphite) 0 1.4px, transparent 1.4px 4px);
  }
  .of.on span {
    font-weight: 600;
  }
  .aside :global(.kinds),
  .aside :global(.by),
  .aside :global(.offers) {
    padding: 16px 20px;
  }
  .aside :global(.watch) {
    padding: 16px 14px 12px;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .aside :global(.watch > h2),
  .aside :global(.watch > p) {
    padding: 0 8px;
  }
  .pr {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    column-gap: 12px;
    width: 100%;
    padding: 6px 12px;
    margin: 2px -2px 0;
    border-radius: 16px;
  }
  .pr.on {
    background: var(--pearl);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .pn {
    font-weight: 560;
    line-height: 1.25;
  }
  .pr small {
    grid-column: 1;
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .pr b {
    grid-column: 2;
    grid-row: 1 / 3;
    align-self: center;
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.026em;
  }
  .quiet {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .list {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: grid;
    align-content: start;
    gap: 6px;
    margin-top: 10px;
  }
  .w {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 2px 10px;
    align-items: center;
    padding: 11px 14px;
    border-radius: 24px;
    background: var(--pearl);
  }
  .tag {
    background: var(--st-unsure-bg);
    color: var(--st-unsure);
    border-radius: 99px;
    padding: 0 9px;
    font-size: var(--t-micro);
    font-weight: 600;
    line-height: 22px;
  }
  .wt b {
    display: block;
    font-weight: 600;
    line-height: 1.25;
  }
  .wt small {
    display: block;
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .wf {
    font-size: var(--t-lead);
  }
  .note {
    grid-column: 1 / -1;
    color: var(--ink-2);
    font-size: var(--t-micro);
    line-height: 1.4;
  }
  .oh {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    margin-bottom: 6px;
  }
  .of {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    padding: 5px 0;
  }
  .of span {
    min-width: 0;
    overflow-wrap: break-word;
  }
  .of b {
    white-space: nowrap;
    font-weight: 600;
  }
  .of small {
    font-weight: 450;
    color: var(--ink-3);
    margin-left: 6px;
  }
  .gone {
    position: absolute;
    left: var(--st-x);
    top: 210px;
    max-width: 44ch;
  }
  @container room (max-width:1090px) {
    .aside {
      align-items: start;
      overflow: visible;
      grid-template: 'a b' auto 'c b' auto 'd b' auto / 1fr 1fr;
      padding: 0 10px 14px;
    }
    .aside :global(.by) {
      grid-area: a;
    }
    .aside :global(.watch) {
      grid-area: b;
      max-height: 460px;
    }
    .aside :global(.offers) {
      grid-area: c;
    }
    .aside :global(.kinds) {
      grid-area: d;
    }
  }
</style>
