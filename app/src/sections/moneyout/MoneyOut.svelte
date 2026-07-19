<script lang="ts">
  import { fade } from 'svelte/transition';
  import { call } from '../../lib/api/client';
  import type { BillSummary } from '../../lib/api/types';
  import { catColor } from '../../lib/design/category';
  import { openDrill, openRef } from '../../lib/evidence/open';
  import { day, money, plural } from '../../lib/format';
  import { stage } from '../../lib/stage/geometry.svelte';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { nav } from '../../lib/stage/navigate.svelte';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Missing from '../../lib/ui/Missing.svelte';
  import Orb from '../../lib/ui/Orb.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import Pill from '../../lib/ui/Pill.svelte';
  import SatinRow from '../../lib/ui/SatinRow.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import VirtualList from '../../lib/ui/VirtualList.svelte';
  import CategorySheet from './CategorySheet.svelte';
  import DuplicateSheet from './DuplicateSheet.svelte';
  import PriceSheet from './PriceSheet.svelte';
  import StockSheet from './StockSheet.svelte';
  import SwatchFan from './SwatchFan.svelte';
  import ThreeWaySheet from './ThreeWaySheet.svelte';
  import { describe, findings, type Finding } from './findings';
  import { billState, flagWords, unpaid } from './words';

  const business_id = app.business!.id;
  const spending = query('spending_get', () => ({ business_id }));
  const spend = $derived(spending.data?.state === 'ok' ? spending.data.data : null);
  const first = query('bills_list', () => ({ business_id, page: { limit: 200 } }));
  const dups = query('bill_duplicates', () => ({ business_id }));
  const prices = query('price_changes', () => ({ business_id }));
  const extras = query('surcharges', () => ({ business_id }));
  const credits = query('credits_outstanding', () => ({ business_id }));

  // Every page of bills is read, one after another, so filtering sees them all.
  let rest = $state.raw<BillSummary[]>([]);
  $effect(() => {
    let cursor = first.data?.next_cursor ?? null,
      live = true;
    const all: BillSummary[] = [];
    void (async () => {
      while (cursor && live) {
        const r = await call('bills_list', { business_id, page: { limit: 200, cursor } });
        all.push(...r.rows);
        cursor = r.next_cursor;
      }
      if (live) rest = all;
    })().catch(problem);
    return () => (live = false);
  });
  const bills = $derived([...(first.data?.rows ?? []), ...rest]);

  let show = $state((nav.intent as { filter?: string } | null)?.filter ?? 'open');
  let cat = $state<string | null>(null);
  const picked = $derived(spend?.categories.find((c) => String(c.category.ref.id) === cat));
  $effect(() => {
    stage.tint = picked ? catColor(picked.category) : null;
  });
  const listed = $derived(
    bills
      .filter((b) => (show === 'open' ? unpaid(b) : show === 'paid' ? b.status === 'paid' : true))
      .filter((b) => !cat || (cat === 'none' ? !b.category : String(b.category?.ref.id) === cat)),
  );

  const cards = $derived.by(() => {
    if (!spend) return [];
    const list = spend.categories
      .filter((c) => c.amount.minor > 0)
      .map((c) => ({
        id: String(c.category.ref.id),
        title: c.category.name,
        figure: money(c.amount, { whole: true }),
        note: `${Math.round(c.share_ppm / 1e4)}% of money out`,
        color: catColor(c.category),
        share: c.share_ppm / 1e6,
      }));
    if (spend.uncategorised.minor > 0)
      list.push({
        id: 'none',
        title: 'No category',
        figure: money(spend.uncategorised, { whole: true }),
        note: 'Not sorted yet',
        color: 'var(--c-other)',
        share: 0,
      });
    return list;
  });
  function openCategory(id: string, el: HTMLElement) {
    if (id === 'none' && spend) void openDrill(el, spend.uncategorised_drill, 'No category');
    else openLayer(el, CategorySheet, { categoryId: Number(id) }, 'Category');
  }

  const found = $derived(findings(dups.data ?? [], prices.data ?? [], extras.data ?? [], bills));
  function openFinding(f: Finding, el: HTMLElement) {
    if (f.kind === 'duplicate') openLayer(el, DuplicateSheet, { group: f.group }, describe(f).title);
    else if (f.kind === 'price') openLayer(el, PriceSheet, { change: f.change }, describe(f).title);
    else if (f.kind === 'three') openLayer(el, ThreeWaySheet, { billId: f.bill.ref.id }, describe(f).title);
    else void openDrill(el, f.surcharge.drill, f.surcharge.name);
  }
  const loaded = $derived(!!(first.data && dups.data && prices.data && extras.data));
  const statement = $derived(
    !loaded
      ? 'Money out'
      : found.length
        ? `${plural(found.length, 'thing')} to check before you pay`
        : 'No problems found in your bills',
  );
  const credit = $derived(credits.data?.[0]);
  const room = $derived(Math.max(1, Math.floor((stage.h - stage.nestH - stage.shelfY - 8) / 56)));
</script>

{#if first.data && spend !== undefined}
  <div class="focal" style:height="{stage.shelfY}px" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
    {#if stage.w && cards.length}<SwatchFan
        items={cards}
        sel={cat}
        width={stage.w}
        height={stage.shelfY}
        onpick={(id) => (cat = id)}
        onopen={openCategory}
      />{/if}
  </div>

  <div class="content" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
    <div class="say">
      <h1>{statement}</h1>
      <p>
        {#if first.data.open_total.minor}<b class="num">{money(first.data.open_total)}</b> in unpaid bills.{:else}No
          unpaid bills.{/if}
        {#if spend}{spend.period.label.split(',')[0]}: <span class="num">{money(spend.total)}</span> out.{/if}
      </p>
    </div>

    <Panel class="ctl" r={30} fill="var(--glass)" edge="var(--glass-edge)">
      <b>{picked ? picked.category.name : cat === 'none' ? 'No category' : 'All spending'}</b>
      <div class="ctl-b">
        {#if cat}
          <Button
            size="s"
            tone="dark"
            onclick={(e) => openCategory(cat!, e.currentTarget.closest<HTMLElement>('.panel')!)}
          >
            Open
          </Button>
          <Button size="s" onclick={() => (cat = null)}>Show all</Button>
        {:else}
          <Button
            size="s"
            tone="dark"
            disabled={!spend}
            onclick={(e) =>
              spend && openDrill(e.currentTarget.closest<HTMLElement>('.panel')!, spend.total_drill, 'Money out')}
          >
            Open rows
          </Button>
        {/if}
        <Button size="s" onclick={(e) => openLayer(e.currentTarget, StockSheet, {}, 'Stock and products')}>
          Stock
        </Button>
      </div>
    </Panel>

    <div class="figs" style:top="{stage.shelfY + 12}px" style:width="{stage.nestW - 14}px">
      <button onclick={(e) => openDrill(e.currentTarget, first.data!.open_drill, 'Unpaid bills')}>
        <span>Unpaid bills</span><b class="num">{money(first.data.open_total, { whole: true })}</b>
      </button>
      {#if room > 1 && spend}<button onclick={(e) => openDrill(e.currentTarget, spend.total_drill, 'Money out')}>
          <span>Out this month</span><b class="num">{money(spend.total, { whole: true })}</b>
        </button>{/if}
      {#if room > 2 && spend}<button
          onclick={(e) => openDrill(e.currentTarget, spend.uncategorised_drill, 'No category')}
        >
          <span>Without a category</span><b class="num">{money(spend.uncategorised, { whole: true })}</b>
        </button>{/if}
    </div>

    <div class="list" style:left="{stage.nestW + 12}px" style:top="{stage.shelfY + 12}px">
      <Panel class="lp" r={36}>
        <header>
          <h2>Bills</h2>
          <Segmented
            size="s"
            label="Which bills"
            options={[
              { id: 'open', label: 'To pay' },
              { id: 'paid', label: 'Paid' },
              { id: 'all', label: 'All' },
            ]}
            bind:value={show}
          />
        </header>
        <div class="rows">
          {#if !listed.length}<p class="empty">
              {!bills.length
                ? 'No bills yet. Import a vendor bill list to check them before paying.'
                : cat
                  ? 'No bills in this category. Show all spending to see the rest.'
                  : 'No bills here.'}
            </p>
          {:else}
            <VirtualList items={listed} rowH={60} label="Bills" key={(b) => b.ref.id}>
              {#snippet row(b)}
                {const st = $derived(billState(b))}
                <button
                  class="row"
                  onclick={(e) => openRef(e.currentTarget, b.ref, `${b.vendor_name} ${b.number ?? ''}`)}
                >
                  <span class="t">
                    <b title={b.vendor_name}>{b.vendor_name}</b>
                    <small>
                      {b.number ?? 'No number'}{b.due_on
                        ? `, due ${day(b.due_on, app.business?.as_of_date ?? undefined)}`
                        : ''}{#if b.flags.length}<em>
                          {' '}· {flagWords[b.flags[0]!]}{b.flags.length > 1 ? ` +${b.flags.length - 1}` : ''}
                        </em>{/if}
                    </small>
                  </span>
                  <span class="p"><Pill tone={st.tone} icon={st.icon} label={st.label} /></span>
                  <span class="a num">{money(b.amount)}</span>
                </button>
              {/snippet}
            </VirtualList>
          {/if}
        </div>
      </Panel>
    </div>

    <div class="nest" style:width="{stage.nestW - 14}px" style:height="{stage.nestH - 14}px">
      <Panel class="cred" shape="knob-tr" r={38} bite={68} ring={9} fill="var(--well)" edge="none">
        <h2>Credits<br />owed to you</h2>
        {#if credit}
          <b class="num">{money(credit.outstanding)}</b>
          <p>
            {credit.vendor_name}{credit.reason ? `, ${credit.reason.toLowerCase()}` : ''}. Not used yet{credits.data!
              .length > 1
              ? `, and ${credits.data!.length - 1} more`
              : ''}.
          </p>
        {:else}<p>None waiting. Import vendor credits to track them.</p>{/if}
      </Panel>
      <div class="kn">
        <Orb
          size={58}
          tone="dark"
          label="Open credits owed to you"
          disabled={!credit}
          onclick={(e: MouseEvent) =>
            credit &&
            openDrill(
              (e.currentTarget as HTMLElement).closest<HTMLElement>('.nest'),
              {
                op: 'rows_query',
                args: { business_id, query: { set: 'records', refs: credits.data!.map((c) => c.ref) } },
              },
              'Credits owed to you',
            )}
        />
      </div>
    </div>
  </div>

  <div class="aside out-aside" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
    <div class="fh">
      <h2>Before you pay</h2>
      <span>{loaded ? plural(found.length, 'finding') : ''}</span>
    </div>
    <div class="fl">
      {#each found as f (f.key)}{const x = $derived(describe(f))}<SatinRow
          tone={x.tone}
          icon={x.icon}
          title={x.title}
          figures={[{ label: x.label, value: x.value }]}
          label="{x.title}. {x.label} {x.value}"
          onopen={(el) => openFinding(f, el)}
        />{:else}{#if loaded}<p class="empty">
            No duplicate bills, double payments, price rises or new surcharges in the records so far.
          </p>{/if}{/each}
    </div>
  </div>
{:else}
  <div class="content" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
    <h1 class="statement">{first.error || spending.error ? 'Money out could not be read' : 'Money out'}</h1>
    <div class="fail">
      {#if first.error || spending.error}<p role="alert">{(first.error ?? spending.error)?.message}</p>
      {:else if spending.data?.state === 'not_available'}<Missing
          reason={spending.data.reason}
          needs={spending.data.needs}
        />{/if}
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
  }
  .content :global(.ctl > b) {
    display: block;
    font-size: var(--t-lead);
    font-weight: 600;
    letter-spacing: -0.02em;
    line-height: 1.25;
  }
  .ctl-b {
    display: flex;
    gap: 6px;
    margin-top: 12px;
  }
  .ctl-b :global(.btn) {
    flex: 1;
    padding: 0 6px;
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
    gap: 8px;
    padding: 0 8px;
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
    grid-template-columns: minmax(0, 1fr) auto minmax(84px, auto);
    align-items: center;
    gap: 10px;
    padding: 0 12px;
    border-radius: 18px;
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .row:hover {
    background: var(--pearl);
    color: var(--on-pearl);
  }
  .t {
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
  .t small {
    font-size: var(--t-micro);
    color: var(--ink-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  em {
    font-style: normal;
    color: var(--st-unsure);
    font-weight: 600;
  }
  .a {
    text-align: right;
    font-weight: 600;
    white-space: nowrap;
  }
  @container (max-width:460px) {
    .row {
      grid-template-columns: minmax(0, 1fr) auto;
    }
    .p {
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
  .nest :global(.cred) {
    height: 100%;
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    overflow: hidden;
  }
  .nest h2 {
    min-height: 44px;
  }
  .nest :global(.cred > b) {
    font-size: var(--t-figure);
    font-weight: 600;
    letter-spacing: -0.03em;
    margin-top: 6px;
  }
  .nest :global(.cred p) {
    font-size: var(--t-label);
    color: var(--ink-3);
    line-height: 1.32;
  }
  .kn {
    position: absolute;
    right: 0;
    top: 0;
  }
  .out-aside {
    grid-template-rows: auto minmax(0, 1fr);
    gap: 10px;
  }
  .fh {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    padding: 12px 22px 0;
  }
  .fh span {
    font-size: var(--t-label);
    color: var(--ink-3);
  }
  .fl {
    display: grid;
    gap: 6px;
    grid-auto-rows: 82px;
    align-content: start;
    overflow-y: auto;
    scrollbar-width: none;
    padding-bottom: 6px;
  }
  /* Product names run long: titles get a third line rather than a cut word. */
  .fl :global(.row .t) {
    -webkit-line-clamp: 3;
    line-clamp: 3;
    font-size: var(--t-label);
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
    .out-aside {
      padding: 0 10px 14px;
    }
    .fl {
      grid-template-columns: repeat(auto-fill, minmax(380px, 1fr));
      overflow: visible;
    }
  }
</style>
