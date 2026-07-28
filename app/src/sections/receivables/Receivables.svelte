<script lang="ts">
  import { fade } from 'svelte/transition';
  import { call } from '../../lib/api/client';
  import type { CustomerSummary, EvidenceRow, Promise as PayPromise } from '../../lib/api/types';
  import { openDrill, openRef } from '../../lib/evidence/open';
  import { day, days, money, plural } from '../../lib/format';
  import { stage } from '../../lib/stage/geometry.svelte';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { nav } from '../../lib/stage/navigate.svelte';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Fan from '../../lib/ui/Fan.svelte';
  import Missing from '../../lib/ui/Missing.svelte';
  import Orb from '../../lib/ui/Orb.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import Pill from '../../lib/ui/Pill.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import VirtualRows from '../../lib/ui/VirtualRows.svelte';
  import CustomerPanel from './CustomerPanel.svelte';
  import Lateness from './Lateness.svelte';
  import PromisesSheet from './PromisesSheet.svelte';
  import { customer } from './patterns';

  const business_id = app.business!.id;
  const overview = query('receivables_overview', () => ({ business_id }));
  const o = $derived(overview.data?.state === 'ok' ? overview.data.data : null);
  const customers = query('customers_list', () => ({ business_id }));
  const byName = $derived(new Map((customers.data?.rows ?? []).map((c) => [c.name, c])));

  let mode = $state('invoices');
  // Nothing filtered until a card is chosen.
  let bucket = $state<string | null>((nav.intent as { bucket?: string } | null)?.bucket ?? null),
    focus = $state(1);
  const chosen = $derived(o?.buckets.find((b) => b.key === bucket));
  const rowsQ = query('rows_query', () => ({
    business_id,
    query: { set: 'receivables_bucket' as const, bucket: bucket ?? 'open' },
    sort: { key: 'date' as const, dir: 'asc' as const },
    page: { limit: 200 },
  }));
  // Later pages are added to the first as the list is scrolled.
  let more = $state.raw<EvidenceRow[]>([]),
    cursor = $state<string | null>(null),
    loading = false;
  $effect(() => {
    const d = rowsQ.data;
    more = [];
    cursor = d?.next_cursor ?? null;
  });
  const invoices = $derived([...(rowsQ.data?.rows ?? []), ...more]);
  async function next() {
    if (!cursor || loading) return;
    loading = true;
    const d = rowsQ.data;
    try {
      const r = await call('rows_query', {
        business_id,
        query: { set: 'receivables_bucket', bucket: bucket ?? 'open' },
        sort: { key: 'date', dir: 'asc' },
        page: { limit: 200, cursor },
      });
      if (d === rowsQ.data) {
        more = [...more, ...r.rows];
        cursor = r.next_cursor;
      }
    } finally {
      loading = false;
    }
  }

  let picked = $state<number | null>(null);
  const focused = $derived(picked ?? o?.attention[0]?.customer.id ?? o?.top_customers[0]?.ref.id ?? null);

  const names = ['Not yet due', '1 to 30 days', '31 to 60 days', '61 to 90 days', 'Over 90 days'];
  const max = $derived(Math.max(1, ...(o?.buckets.map((b) => b.amount.minor) ?? [])));
  const cards = $derived(
    (o?.buckets ?? []).map((b, i) => ({
      id: b.key,
      title: names[i] ?? b.label,
      figure: money(b.amount, { whole: true }),
      note: b.count ? plural(b.count, 'invoice') : 'Nothing here',
      mat: ['m-pearl', 'm-champagne', 'm-tide', 'm-iris', 'm-champagne'][i],
      share: b.count ? b.amount.minor / max : undefined,
      missing: !b.count,
      icon: 'open',
    })),
  );
  const setFocus = (i: number) => {
    focus = i;
    bucket = o?.buckets[i]?.key ?? null;
  };

  // Promises across everyone who owes, for the nested tile.
  let promises = $state.raw<PayPromise[] | null>(null);
  $effect(() => {
    const rows = customers.data?.rows.filter((c) => c.open_count > 0).slice(0, 40);
    const version = app.version;
    if (!rows) return;
    void Promise.all(rows.map((c) => customer(business_id, c.ref.id, version))).then(
      (all) => (promises = all.flatMap((c) => c.promises)),
      problem,
    );
  });
  const waiting = $derived((promises ?? []).filter((p) => p.status === 'open').length),
    missed = $derived((promises ?? []).filter((p) => p.status === 'broken').length);

  const room = $derived(Math.max(1, Math.floor((stage.h - stage.nestH - stage.shelfY - 8) / 56)));
  const statement = $derived(
    !o ? 'Receivables' : o.overdue_total.minor > 0 ? `${money(o.overdue_total)} is overdue` : 'Nothing is overdue',
  );
  const due = (r: EvidenceRow) => (r.date ? days(r.date, o!.as_of) : 0);
  let nestEl = $state<HTMLElement>();
  const promisesSheet = () => openLayer(nestEl!, PromisesSheet, {}, 'Promises to pay');
</script>

{#snippet habit(c: CustomerSummary | undefined)}
  {#if c}{#await customer(business_id, c.ref.id, app.version) then d}<Lateness pattern={d.pattern} />{/await}{/if}
{/snippet}

{#if o}
  <div class="focal" style:height="{stage.shelfY}px" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
    {#if stage.w}<Fan
        items={cards}
        bind:focus={() => focus, setFocus}
        width={stage.w}
        height={stage.shelfY}
        label="Invoices by age"
        onopen={(c, el) => {
          const b = o.buckets.find((x) => x.key === c.id)!;
          bucket = b.key;
          void openDrill(el, b.drill, b.label);
        }}
      />{/if}
  </div>

  <div class="content" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
    <div class="say">
      <h1>{statement}</h1>
      <p>
        {#if o.attention[0]}{o.attention[0].customer_name} is {plural(o.attention[0].days_overdue, 'day')} late with
          {money(o.attention[0].open)}.{/if}
        {#if o.top_customers[0]}{o.top_customers[0].name} owes the most, {money(o.top_customers[0].open)}.{/if}
      </p>
    </div>

    <Panel class="ctl" r={30} fill="var(--glass)" edge="var(--glass-edge)">
      <b>Show</b>
      <Segmented
        size="s"
        label="Show"
        options={[
          { id: 'invoices', label: 'Invoices' },
          { id: 'customers', label: 'Customers' },
        ]}
        bind:value={mode}
      />
    </Panel>

    <div class="figs" style:top="{stage.shelfY + 12}px" style:width="{stage.nestW - 14}px">
      <button onclick={(e) => openDrill(e.currentTarget, o.open_drill, 'Open invoices')}>
        <span>Owed to you</span><b class="num">{money(o.open_total, { whole: true })}</b>
      </button>
      {#if room > 1}<button onclick={(e) => openDrill(e.currentTarget, o.overdue_drill, 'Overdue invoices')}>
          <span>Overdue</span><b class="num">{money(o.overdue_total, { whole: true })}</b>
        </button>{/if}
      {#if room > 2}<button onclick={(e) => openDrill(e.currentTarget, o.disputed_drill, 'Disputed invoices')}>
          <span>Disputed</span><b class="num">{money(o.disputed_total, { whole: true })}</b>
        </button>{/if}
    </div>

    <div class="list" style:left="{stage.nestW + 12}px" style:top="{stage.shelfY + 12}px">
      <Panel class="lp" r={36}>
        <header>
          <h2>{mode === 'customers' ? 'Customers' : (chosen?.label ?? 'Open invoices')}</h2>
          {#if mode === 'invoices' && bucket}<Button size="s" onclick={() => (bucket = null)}>Show all</Button>{/if}
        </header>
        <div class="rows">
          {#if mode === 'invoices'}
            {#if rowsQ.error}<p class="empty" role="alert">{rowsQ.error.message}</p>
            {:else if rowsQ.data && !invoices.length}<p class="empty">
                No invoices here. Choose another age or show all.
              </p>
            {:else}
              <VirtualRows items={invoices} rowH={60} label="Invoices" key={(r) => r.ref.id} onend={next}>
                {#snippet row(r)}
                  {const c = $derived(byName.get(r.counterparty ?? ''))}
                  {const late = $derived(due(r))}
                  <button
                    class={['row', c?.ref.id === focused && 'on']}
                    onclick={(e) => {
                      if (c) picked = c.ref.id;
                      void openRef(e.currentTarget, r.ref, r.description);
                    }}
                    onfocus={() => c && (picked = c.ref.id)}
                  >
                    <span class="t">
                      <b title={r.counterparty}>{r.counterparty}</b>
                      <small>
                        {r.description.replace('Invoice ', '')}{r.date ? `, due ${day(r.date, o!.as_of)}` : ''}
                      </small>
                    </span>
                    <span class="h">{@render habit(c)}</span>
                    <span class="s">
                      <b class="num">{money(r.amount)}</b>
                      {#if late > 0}<span class="lt">{plural(late, 'day')} late</span>{:else}<small>not due</small>{/if}
                    </span>
                  </button>
                {/snippet}
              </VirtualRows>
            {/if}
          {:else if customers.data && !customers.data.rows.length}<p class="empty">No customers yet.</p>
          {:else}
            <VirtualRows items={customers.data?.rows ?? []} rowH={60} label="Customers" key={(c) => c.ref.id}>
              {#snippet row(c)}
                <button
                  class={['row', c.ref.id === focused && 'on']}
                  onclick={(e) => {
                    picked = c.ref.id;
                    void openRef(e.currentTarget, c.ref, c.name);
                  }}
                  onfocus={() => (picked = c.ref.id)}
                >
                  <span class="t">
                    <b title={c.name}>{c.name}</b>
                    <small>{plural(c.open_count, 'open invoice')}</small>
                  </span>
                  <span class="h">{@render habit(c)}</span>
                  <span class="s">
                    <b class="num">{money(c.open)}</b>
                    {#if c.overdue.minor > 0}<span class="lt">{money(c.overdue)} late</span>{:else}<small>
                        none late
                      </small>{/if}
                  </span>
                </button>
              {/snippet}
            </VirtualRows>
          {/if}
        </div>
      </Panel>
    </div>

    <div class="nest" style:width="{stage.nestW - 14}px" style:height="{stage.nestH - 14}px">
      <Panel class="prom" shape="knob-tr" r={38} bite={68} ring={9} fill="var(--well)" edge="none" bind:el={nestEl}>
        <h2>Promises<br />to pay</h2>
        {#if !promises}<p>Checking your invoices.</p>
        {:else if promises.length}
          <p><b class="num">{waiting}</b> waiting, <b class="num">{missed}</b> missed</p>
          {#if missed}<span><Pill tone="late" icon="gap" label="Follow up" /></span>{/if}
        {:else}<p>None recorded. Open an invoice to add one.</p>{/if}
        <div class="go"><Button size="s" onclick={promisesSheet}>See all</Button></div>
      </Panel>
      <div class="kn"><Orb size={58} tone="dark" label="Open promises to pay" onclick={promisesSheet} /></div>
    </div>
  </div>

  <div class="aside recv-aside" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
    {#if focused}{#key focused}<CustomerPanel id={focused} />{/key}{/if}
    {#if o.attention.length > 1}
      <div class="att">
        <h2>Also overdue</h2>
        {#each o.attention.filter((i) => i.customer.id !== focused).slice(0, 4) as i (i.ref.id)}
          <button onclick={() => (picked = i.customer.id)}>
            <span><b>{i.customer_name}</b><small>{i.number}, {plural(i.days_overdue, 'day')} late</small></span>
            <b class="num">{money(i.open)}</b>
          </button>
        {/each}
      </div>
    {/if}
  </div>
{:else}
  <div class="content" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
    <h1 class="statement">
      {overview.error ? 'Receivables could not be read' : overview.data ? 'No invoices yet' : 'Receivables'}
    </h1>
    <div class="fail">
      {#if overview.data?.state === 'not_available'}<Missing
          reason={overview.data.reason}
          needs={overview.data.needs}
        />
      {:else if overview.error}<p role="alert">{overview.error.message}</p>{/if}
    </div>
  </div>
{/if}

<style>
  .say {
    position: absolute;
    left: 32px;
    top: 82px;
    width: min(calc(100% - 340px), 440px);
    pointer-events: none;
  }
  h1 {
    font-size: var(--t-display);
    font-weight: 600;
    letter-spacing: -0.036em;
    word-spacing: 0.05em;
    line-height: 1.01;
    text-wrap: balance;
  }
  .say p {
    margin-top: 12px;
    color: var(--ink-2);
    font-size: 0.9375rem;
    line-height: 1.35;
    max-width: 38ch;
  }
  .content :global(.ctl) {
    position: absolute;
    right: 22px;
    top: 80px;
    width: 250px;
    padding: 17px 18px;
    display: grid;
    gap: 10px;
    justify-items: start;
  }
  .content :global(.ctl > b) {
    font-size: var(--t-lead);
    font-weight: 600;
    letter-spacing: -0.02em;
  }
  .figs {
    position: absolute;
    left: 12px;
    display: grid;
    gap: 4px;
  }
  .figs button {
    display: grid;
    padding: 4px 16px;
    height: 52px;
    border-radius: 18px;
    align-content: center;
  }
  .figs button:hover {
    background: color-mix(in srgb, var(--pearl) 45%, transparent);
  }
  .figs span {
    font-size: var(--t-label);
    color: var(--ink-2);
    line-height: 1.2;
  }
  .figs b {
    font-size: var(--t-figure);
    font-weight: 600;
    letter-spacing: -0.032em;
    line-height: 1.15;
  }
  .list {
    position: absolute;
    right: 14px;
    bottom: 14px;
  }
  .list :global(.lp) {
    height: 100%;
    padding: 14px 10px 10px;
    display: flex;
    flex-direction: column;
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    min-height: 30px;
    padding: 0 10px;
    gap: 8px;
  }
  h2 {
    font-size: 1.125rem;
    font-weight: 600;
    letter-spacing: -0.025em;
    line-height: 1.2;
  }
  .rows {
    flex: 1;
    min-height: 0;
    margin-top: 6px;
    container-type: inline-size;
  }
  .row {
    width: 100%;
    height: 58px;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 118px minmax(92px, auto);
    align-items: center;
    gap: 12px;
    padding: 0 12px;
    border-radius: 18px;
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .row.on {
    background: var(--pearl);
    color: var(--on-pearl);
    box-shadow: none;
  }
  .t,
  .s {
    display: grid;
    min-width: 0;
    line-height: 1.25;
  }
  .t b {
    font-weight: 560;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  .t small,
  .s small,
  .lt {
    font-size: var(--t-micro);
    color: var(--ink-3);
    white-space: nowrap;
  }
  .lt {
    color: var(--st-late);
    font-weight: 600;
  }
  .s {
    text-align: right;
  }
  .s b {
    font-weight: 600;
    white-space: nowrap;
  }
  @container (max-width:440px) {
    .row {
      grid-template-columns: minmax(0, 1fr) auto;
    }
    .h {
      display: none;
    }
  }
  .empty {
    padding: 16px 12px;
    color: var(--ink-2);
    font-size: var(--t-label);
  }
  .nest {
    position: absolute;
    left: 4px;
    bottom: 3px;
  }
  .nest :global(.prom) {
    height: 100%;
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .nest h2 {
    min-height: 44px;
  }
  .nest :global(.prom p) {
    font-size: var(--t-label);
    color: var(--ink-3);
    line-height: 1.35;
  }
  .nest :global(.prom p b) {
    color: var(--ink);
    font-size: 1.125rem;
  }
  .go {
    margin-top: auto;
  }
  .kn {
    position: absolute;
    right: 0;
    top: 0;
  }
  .recv-aside {
    grid-template-rows: auto auto;
    align-content: start;
    overflow-y: auto;
    scrollbar-width: none;
    gap: 12px;
  }
  .att {
    display: grid;
    padding: 6px 4px;
  }
  .att h2 {
    padding: 0 14px 6px;
  }
  .att button {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    text-align: left;
    padding: 8px 14px;
    border-radius: 18px;
    min-height: 48px;
  }
  .att button:hover {
    background: var(--pearl);
    color: var(--on-pearl);
  }
  .att span {
    display: grid;
    min-width: 0;
    line-height: 1.25;
  }
  .att span b {
    font-weight: 560;
  }
  .att small {
    font-size: var(--t-micro);
    opacity: 0.7;
  }
  .fail {
    position: absolute;
    left: 32px;
    top: 210px;
    color: var(--ink-2);
  }
  @container room (max-width:860px) {
    .content :global(.ctl) {
      width: 226px;
    }
    .say {
      width: calc(100% - 290px);
    }
    h1 {
      font-size: 2.5rem;
    }
  }
  @container room (max-width:1090px) {
    .recv-aside {
      grid-template-columns: 1fr 1fr;
      grid-template-rows: auto;
      padding: 0 10px 14px;
      overflow: visible;
    }
  }
</style>
