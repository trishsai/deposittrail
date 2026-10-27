<script lang="ts">
  // The exact rows behind a figure. The total printed here equals the figure that was opened.
  import { tick } from 'svelte';
  import { ApiError, follow } from '../api/client';
  import type { Drill, EvidenceRow, RowPage, RowSet } from '../api/types';
  import { day, money, plural, words } from '../format';
  import { app } from '../state/app.svelte';
  import { catColor } from '../design/category';
  import { fileStem, saveRows } from '../files/export';
  import Button from '../ui/Button.svelte';
  import SheetFrame from '../ui/SheetFrame.svelte';
  import State from '../ui/State.svelte';
  import Sources from './Sources.svelte';
  import { openRef } from './open';
  import { edges } from '../design/edges';
  import { rowFor, tabRow } from '../ui/rows';
  let { drill, label }: { drill: Drill; label: string } = $props();

  let page = $state.raw<RowPage | null>(null),
    rows = $state.raw<EvidenceRow[]>([]),
    error = $state(''),
    more = $state(false);
  let box: HTMLElement | undefined = $state(),
    top = $state(0),
    view = $state(600),
    active = $state(0);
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

  // Up to eight rows make a medium sheet as tall as its rows; a longer list takes the large one.
  const short = $derived(!!page && page.total_count <= 8);

  const set = $derived(drill.op === 'rows_query' ? (drill.args as { query?: RowSet }).query : undefined);
  let saving = $state(false);
  async function save(query: RowSet) {
    saving = true;
    await saveRows(fileStem(page?.title ?? label), query);
    saving = false;
  }

  // Only the rows in view are in the page, so a hundred thousand of them scroll like ten.
  const from = $derived(Math.max(0, Math.floor(top / ROW) - 6)),
    to = $derived(Math.min(rows.length, Math.ceil((top + view) / ROW) + 6)),
    stop = $derived(tabRow(active, from, to, top, ROW));
  function scrolled() {
    top = box?.scrollTop ?? 0;
    if (page?.next_cursor && to > rows.length - 40) void load(page.next_cursor);
  }
  async function move(e: KeyboardEvent) {
    const next = box && rowFor(e, box, ROW, rows.length);
    if (next == null) return;
    scrolled();
    await tick();
    box?.querySelector<HTMLElement>(`[data-i="${next}"] button`)?.focus({ preventScroll: true });
  }
</script>

<SheetFrame
  size={short ? 'medium' : 'large'}
  fill={!short}
  ready={!!page || !!error}
  title={page?.title ?? label}
  figure={page?.total ? money(page.total) : ''}
  footer={set && rows.length ? keep : undefined}
  sub={page ? `${plural(page.total_count, 'record')}. ${words(page.definition ?? '')}` : ''}
>
  {#if error}<p class="note" role="alert">{error}</p>
  {:else if page && !rows.length}<p class="note">No records in this period.</p>{/if}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_interactive_supports_focus -->
  <div
    class="list"
    {@attach edges}
    bind:this={box}
    bind:clientHeight={view}
    onscroll={scrolled}
    onkeydown={move}
    role="table"
    aria-label={page?.title ?? label}
    aria-rowcount={page?.total_count}
  >
    <div style:height="{rows.length * ROW}px" class="pad" role="rowgroup">
      {#each rows.slice(from, to) as r, i (r.ref.kind + r.ref.id + '-' + (from + i))}
        <div
          role="row"
          class="r hov"
          aria-rowindex={from + i + 1}
          data-i={from + i}
          data-rest={from + i === stop ? undefined : ''}
          onfocusin={() => (active = from + i)}
          style:transform="translateY({(from + i) * ROW}px)"
        >
          <span role="cell" class="d num">{r.date ? day(r.date, app.business?.as_of_date ?? undefined) : ''}</span>
          <span role="cell" class="tc">
            <button class="t" onclick={(e) => openRef(e.currentTarget.closest('.r'), r.ref, r.description)}>
              <b>{r.description}</b>
              {#if r.sources.length}<Sources sources={r.sources} max={1} />{:else if r.basis}<span class="basis">
                  Estimate: {words(r.basis)}
                </span>{/if}
            </button>
          </span>
          <span role="cell" class="c">
            {#if r.category}<i style:background={catColor(r.category)}></i><span>{r.category.name}</span>{/if}
          </span>
          <span role="cell">
            {#if r.state}<State state={r.state} label={r.state_label ?? undefined} />{/if}
          </span>
          <span role="cell" class="a num">{money(r.amount)}</span>
        </div>
      {/each}
    </div>
  </div>
</SheetFrame>

{#snippet keep()}
  {#if set}<Button size="s" busy={saving} onclick={() => save(set)}>Save as CSV</Button>{/if}
{/snippet}

<style>
  /* In line with the title above it. */
  .note {
    padding: 8px 28px 14px;
  }
  .list {
    flex: 1;
    min-height: 0;
    overflow: auto;
    container: rows / inline-size;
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
    grid-template-columns: 78px minmax(0, 1fr) minmax(0, 184px) auto 116px;
    align-items: center;
    gap: 20px;
  }
  /* A straight hairline, inset to the text; hover lifts the row over it. */
  .r::after {
    content: '';
    position: absolute;
    left: 20px;
    right: 20px;
    bottom: 0;
    height: 1px;
    background: var(--line);
  }
  @media (hover: hover) {
    .r:hover::after {
      opacity: 0;
    }
  }
  .d {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  /* The cell a row needs around its button; the button keeps its place in the grid. */
  .tc {
    display: contents;
  }
  .t {
    min-width: 0;
    display: grid;
    justify-items: start;
    text-align: left;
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
    min-width: 0;
  }
  .c span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .c i {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    flex: none;
  }
  .a {
    text-align: right;
    font-weight: 560;
  }
  @container rows (max-width: 640px) {
    .r {
      grid-template-columns: 64px minmax(0, 1fr) auto 100px;
    }
    .c {
      display: none;
    }
  }
</style>
