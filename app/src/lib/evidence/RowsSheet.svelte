<script lang="ts">
  // The exact rows behind a figure. The total printed here equals the figure that was opened.
  import { ApiError, follow } from '../api/client';
  import type { Drill, EvidenceRow, RowPage } from '../api/types';
  import { day, money, plural } from '../format';
  import { app } from '../state/app.svelte';
  import { catColor } from '../design/category';
  import Panel from '../ui/Panel.svelte';
  import State from '../ui/State.svelte';
  import Sources from './Sources.svelte';
  import { openRef } from './open';
  let { drill, label }: { drill: Drill; label: string } = $props();

  let page = $state.raw<RowPage | null>(null),
    rows = $state.raw<EvidenceRow[]>([]),
    error = $state(''),
    more = $state(false);
  let box: HTMLElement | undefined = $state(),
    top = $state(0),
    view = $state(600);
  const ROW = 56;

  async function load(cursor: string | null) {
    if (more) return;
    more = true;
    try {
      const args = {
        business_id: app.business?.id,
        ...(drill.args as object),
        ...(cursor ? { page: { cursor, limit: 200 } } : {}),
      };
      const r = await follow({ op: drill.op, args });
      page = r;
      rows = cursor ? [...rows, ...r.rows] : r.rows;
      error = '';
    } catch (e) {
      error = e instanceof ApiError ? e.message : String(e);
    } finally {
      more = false;
    }
  }
  $effect(() => {
    void app.version;
    void load(null);
  });

  // Only the rows in view are in the page, so a hundred thousand of them scroll like ten.
  const from = $derived(Math.max(0, Math.floor(top / ROW) - 6)),
    to = $derived(Math.min(rows.length, Math.ceil((top + view) / ROW) + 6));
  function scrolled() {
    top = box?.scrollTop ?? 0;
    if (page?.next_cursor && to > rows.length - 40) void load(page.next_cursor);
  }
</script>

<div class="sheet-rows">
  <Panel class="lead" r={40} fill="var(--satin)" edge="var(--ring-soft)">
    <h1>{page?.title ?? label}</h1>
    <div class="total">
      {#if page?.total}<b class="num">{money(page.total)}</b>{/if}{#if page}<span>
          {plural(page.total_count, 'record')}
        </span>{/if}
    </div>
    {#if page?.definition}<p>{page.definition}</p>{/if}
  </Panel>
  {#if error}<p class="note" role="alert">{error}</p>
  {:else if page && !rows.length}<p class="note">No records in this period.</p>{/if}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div
    class="list"
    bind:this={box}
    bind:clientHeight={view}
    onscroll={scrolled}
    tabindex="0"
    role="table"
    aria-label={page?.title ?? label}
    aria-rowcount={page?.total_count}
  >
    <div style:height="{rows.length * ROW}px" class="pad" role="rowgroup">
      {#each rows.slice(from, to) as r, i (r.ref.kind + r.ref.id + '-' + (from + i))}
        <div role="row" class="r" aria-rowindex={from + i + 1} style:transform="translateY({(from + i) * ROW}px)">
          <span role="cell" class="d num">{r.date ? day(r.date, app.business?.as_of_date ?? undefined) : ''}</span>
          <button class="t" onclick={(e) => openRef(e.currentTarget.parentElement, r.ref, r.description)}>
            <b>{r.description}</b>
            {#if r.sources.length}<Sources sources={r.sources} max={1} />{:else if r.basis}<span class="basis">
                Estimate: {r.basis}
              </span>{/if}
          </button>
          <span role="cell" class="c">
            {#if r.category}<i style:background={catColor(r.category)}></i>{r.category.name}{/if}
          </span>
          <span role="cell">
            {#if r.state}<State state={r.state} label={r.state_label ?? undefined} />{/if}
          </span>
          <span role="cell" class="a num">{money(r.amount)}</span>
        </div>
      {/each}
    </div>
  </div>
</div>

<style>
  .sheet-rows {
    height: 100%;
    display: grid;
    grid-template-rows: auto auto minmax(0, 1fr);
    padding: 12px 14px 14px 12px;
  }
  .sheet-rows :global(.lead) {
    padding: 28px 84px 26px 32px;
  }
  h1 {
    font-size: 1.75rem;
    font-weight: 600;
    letter-spacing: -0.03em;
    line-height: 1.12;
    max-width: 24em;
    text-wrap: balance;
  }
  .total {
    display: flex;
    align-items: baseline;
    gap: 14px;
    margin-top: 8px;
  }
  .total b {
    font-size: var(--t-hero-figure);
    font-weight: 600;
    letter-spacing: -0.042em;
    line-height: 1.1;
  }
  .total span {
    color: var(--ink-2);
  }
  p {
    color: var(--ink-2);
    font-size: var(--t-label);
    max-width: 74ch;
    margin-top: 8px;
  }
  .note {
    padding: 20px 32px;
  }
  .list {
    grid-row: 3;
    overflow: auto;
    margin-top: 10px;
    padding: 0 12px;
    contain: strict;
  }
  .pad {
    position: relative;
  }
  .r {
    position: absolute;
    left: 0;
    right: 0;
    height: 56px;
    padding: 0 20px;
    border-radius: 20px;
    display: grid;
    grid-template-columns: 78px minmax(0, 1fr) minmax(0, 150px) auto 116px;
    align-items: center;
    gap: 14px;
    box-shadow: inset 0 -1px 0 var(--line);
  }
  @media (hover: hover) {
    .r:hover {
      background: var(--sheet-2);
      box-shadow: none;
    }
  }
  .d {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .t {
    min-width: 0;
    display: grid;
  }
  .t b {
    font-weight: 560;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .t :global(.src),
  .basis {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: var(--t-micro);
    color: var(--ink-3);
  }
  .c {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: var(--t-label);
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
  }
  .c i {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    flex: none;
  }
  .a {
    text-align: right;
    font-weight: 580;
  }
</style>
