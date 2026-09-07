<script lang="ts">
  // The whole bank ledger. Rows arrive a page at a time and only those in view are drawn.
  import { untrack } from 'svelte';
  import { call } from '../api/client';
  import type { Category, EvidenceRow, RowPage, SortKey, StageState, TxnFilter } from '../api/types';
  import { catColor, palette } from '../design/category';
  import { openRef } from '../evidence/open';
  import { count, day, money, plural } from '../format';
  import { app } from '../state/app.svelte';
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';
  import SheetFrame from '../ui/SheetFrame.svelte';
  import State from '../ui/State.svelte';
  import { openSource } from './open';
  import { saveRows } from './export';
  import Virtual from './Virtual.svelte';
  import DateField from '../ui/DateField.svelte';

  let { filter: initial = {} }: { filter?: TxnFilter } = $props();

  let f = $state({
    search: '',
    account: '',
    direction: '',
    category: '',
    state: '',
    from: '',
    to: '',
    min: '',
    max: '',
  });
  untrack(() => {
    f.search = initial.search ?? '';
    f.account = initial.account_id != null ? String(initial.account_id) : '';
  });
  let sort = $state<{ key: SortKey; dir: 'asc' | 'desc' }>({ key: 'date', dir: 'desc' });
  let page = $state.raw<RowPage | null>(null),
    rows = $state.raw<EvidenceRow[]>([]),
    categories = $state.raw<Category[]>([]),
    error = $state(''),
    loading = $state(true),
    turn = 0;
  let busy = false;
  let list: Virtual<EvidenceRow> | undefined = $state(),
    active = $state(0),
    more = $state(false);

  const accounts = $derived((app.detail?.accounts ?? []).filter((a) => a.kind !== 'processor'));
  const minor = (v: string) => {
    const n = Number(v.replace(/[$,\s]/g, ''));
    return v.trim() && Number.isFinite(n) ? Math.round(Math.abs(n) * 100) : null;
  };
  const query = $derived<TxnFilter>({
    search: f.search.trim() || null,
    account_id: f.account ? Number(f.account) : null,
    direction: (f.direction || null) as TxnFilter['direction'],
    category_id: f.category ? Number(f.category) : null,
    match_state: (f.state || null) as StageState | null,
    date_from: f.from || null,
    date_to: f.to || null,
    amount_min_minor: minor(f.min),
    amount_max_minor: minor(f.max),
  });
  const filtered = $derived(Object.values(f).some(Boolean));

  async function load(cursor: string | null) {
    const business = app.business?.id;
    if (!business || (cursor && busy)) return;
    const mine = cursor ? turn : ++turn;
    busy = true;
    loading = true;
    try {
      const r = await call('transactions_list', {
        business_id: business,
        filter: $state.snapshot(query) as TxnFilter,
        sort: $state.snapshot(sort),
        page: { cursor, limit: 500 },
      });
      if (mine !== turn) return;
      page = r;
      rows = cursor ? [...rows, ...r.rows] : r.rows;
      error = '';
      if (!cursor) list?.rewind();
    } catch (e) {
      if (mine === turn) error = e instanceof Error ? e.message : String(e);
    } finally {
      if (mine === turn) {
        busy = false;
        loading = false;
      }
    }
  }
  let timer: ReturnType<typeof setTimeout>,
    first = true;
  $effect(() => {
    void app.version;
    void query;
    void sort.key;
    void sort.dir;
    clearTimeout(timer);
    timer = setTimeout(() => untrack(() => void load(null)), first ? 0 : 180);
    first = false;
    return () => clearTimeout(timer);
  });
  $effect(() => {
    const id = app.business?.id;
    if (id)
      void call('categories_list', { business_id: id }).then(
        (c) => (categories = c),
        () => {},
      );
  });

  const by = (key: SortKey) =>
    (sort =
      sort.key === key
        ? { key, dir: sort.dir === 'asc' ? 'desc' : 'asc' }
        : { key, dir: key === 'description' ? 'asc' : 'desc' });
  const arrow = (key: SortKey) => (sort.key === key ? (sort.dir === 'asc' ? ' ↑' : ' ↓') : '');
  const clear = () =>
    (f = { search: '', account: '', direction: '', category: '', state: '', from: '', to: '', min: '', max: '' });
  const asOf = $derived(app.business?.as_of_date ?? undefined);
  let saving = $state(false);
  async function save() {
    saving = true;
    await saveRows(
      filtered ? 'bank-transactions-filtered' : 'bank-transactions',
      { set: 'bank_transactions', filter: $state.snapshot(query) as TxnFilter },
      { sort: $state.snapshot(sort) },
    );
    saving = false;
  }
</script>

<SheetFrame
  title="All transactions"
  footer={rows.length ? keep : undefined}
  sub={page
    ? `${plural(page.total_count, filtered ? 'matching row' : 'bank row')}${page.total ? `, net ${money(page.total)}` : ''}.`
    : 'Reading the ledger.'}
  fill
>
  {#snippet lead()}
    <div class={['filters', more && 'open']}>
      <input
        autocomplete="off"
        class="field wide"
        type="search"
        aria-label="Search descriptions"
        placeholder="Search descriptions"
        bind:value={f.search}
      />
      <select class="field" aria-label="Account" bind:value={f.account}>
        <option value="">All accounts</option>
        {#each accounts as a (a.id)}<option value={String(a.id)}>{a.name}</option>{/each}
      </select>
      <select class="field" aria-label="Money in or out" bind:value={f.direction}>
        <option value="">In and out</option>
        <option value="in">Money in</option>
        <option value="out">Money out</option>
      </select>
      <select class="field" aria-label="Category" bind:value={f.category}>
        <option value="">All categories</option>
        {#each categories as c (c.id)}<option value={String(c.id)}>{c.name}</option>{/each}
      </select>
      <span class="extra">
        <select class="field" aria-label="Matching state" bind:value={f.state}>
          <option value="">Any state</option>
          <option value="matched">Matched</option>
          <option value="partial">Matched with a difference</option>
          <option value="uncertain">Needs your decision</option>
          <option value="missing">Not matched</option>
        </select>
        <span class="range" role="group" aria-label="Date range">
          <DateField bare hint="Any date" aria-label="From date" bind:value={f.from} />
          <span>to</span>
          <DateField bare hint="Any date" aria-label="To date" bind:value={f.to} />
        </span>
        <span class="range amounts" role="group" aria-label="Amount range">
          <input
            autocomplete="off"
            inputmode="decimal"
            aria-label="Smallest amount"
            placeholder="Least $"
            aria-invalid={!!f.min.trim() && minor(f.min) == null}
            bind:value={f.min}
          />
          <span>to</span>
          <input
            autocomplete="off"
            inputmode="decimal"
            aria-label="Largest amount"
            placeholder="Most $"
            aria-invalid={!!f.max.trim() && minor(f.max) == null}
            bind:value={f.max}
          />
        </span>
      </span>
      <span class="toggle">
        <Button size="s" aria-expanded={more} onclick={() => (more = !more)}>
          {more ? 'Fewer filters' : 'More filters'}
        </Button>
      </span>
      {#if filtered}<Button size="s" onclick={clear}>Clear</Button>{/if}
    </div>
  {/snippet}
  <div class="table">
    <div class="head">
      <button onclick={() => by('date')} aria-label="Sort by date">Date{arrow('date')}</button>
      <button onclick={() => by('description')} aria-label="Sort by description">
        Description{arrow('description')}
      </button>
      <span class="cat">Category</span>
      <span class="st">State</span>
      <span class="src">Source</span>
      <button class="amt" onclick={() => by('amount')} aria-label="Sort by amount">Amount{arrow('amount')}</button>
    </div>
    {#if error}<p class="note" role="alert">{error}</p>
    {:else if page && !rows.length && !loading}
      <p class="note">
        {filtered ? 'No rows match these filters.' : 'No bank rows yet. Import a bank statement to fill this.'}
      </p>
    {/if}
    <div class="vl" aria-busy={loading}>
      <Virtual
        bind:this={list}
        items={rows}
        height={52}
        label="Bank transactions"
        bind:active
        key={(r) => r.ref.id}
        onend={() => page?.next_cursor && void load(page.next_cursor)}
      >
        {#snippet row(r: EvidenceRow, _i: number, on: boolean)}
          <div class={['r hov', on && 'on']}>
            <span class="num d">{r.date ? day(r.date, asOf) : ''}</span>
            <button
              class="t"
              data-open
              tabindex={on ? 0 : -1}
              title={r.description}
              onclick={(e) => openRef(e.currentTarget.parentElement, r.ref, r.description)}
            >
              {r.description}
            </button>
            <span class="cat">
              {#if r.category}
                <!-- Income has no colour of its own, so it has no dot. -->
                {#if r.category.custom_colour || palette.includes(r.category.colour_key)}<i
                    style:background={catColor(r.category)}
                  ></i>{/if}{r.category.name}
              {/if}
            </span>
            <span class="st">
              {#if r.state}<State state={r.state} label={r.state_label ?? undefined} />{/if}
            </span>
            <span class="src">
              {#if r.sources[0]}{const s = $derived(r.sources[0])}
                <button
                  class="file"
                  tabindex={on ? 0 : -1}
                  title="{s.file_name}, row {count(s.row_number)}"
                  onclick={(e) => openSource(e.currentTarget, s)}
                >
                  <Icon name="invoice" size={14} />row {count(s.row_number)}
                </button>
              {/if}
            </span>
            <span class="amt num">{money(r.amount)}</span>
          </div>
        {/snippet}
      </Virtual>
    </div>
  </div>
</SheetFrame>

{#snippet keep()}
  <Button size="s" busy={saving} onclick={save}>{filtered ? 'Save these rows as CSV' : 'Save as CSV'}</Button>
{/snippet}

<style>
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
    margin-top: 12px;
    container-type: inline-size;
    margin-right: -52px;
  }
  .extra {
    display: contents;
  }
  .filters .field,
  .range {
    height: 34px;
    border-radius: 99px;
    font-size: var(--t-label);
    background-color: var(--field-fill);
  }
  .filters select.field {
    width: 132px;
    background-position:
      calc(100% - 18px) 14px,
      calc(100% - 13px) 14px;
  }
  .filters .wide {
    width: 176px;
  }
  .range {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 0 10px;
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--ink-3);
  }
  .range :global(input) {
    width: 112px;
    height: 34px;
    border: 0;
    padding: 0 2px;
    background: transparent;
    color: var(--ink);
    user-select: text;
    -webkit-user-select: text;
  }
  .range :global(.hint) {
    inset: 0;
    justify-content: center;
  }
  .amounts input {
    width: 62px;
    height: 26px;
    border-radius: 8px;
    text-align: center;
  }
  .toggle {
    display: none;
  }
  /* Narrower: the state, date and amount filters wait behind "More filters". */
  @container (max-width: 1100px) {
    .extra {
      display: none;
      order: 1;
      width: 100%;
      flex-wrap: wrap;
      gap: 6px;
    }
    .open .extra {
      display: flex;
    }
    .toggle {
      display: inline-flex;
    }
  }
  .table {
    flex: 1;
    min-height: 260px;
    display: grid;
    grid-template-rows: auto auto minmax(0, 1fr);
    min-height: 0;
    container-type: inline-size;
    padding: 0 8px;
  }
  .head,
  .r {
    display: grid;
    grid-template-columns: 96px minmax(0, 1fr) 138px 190px 92px 112px;
    gap: 12px;
    align-items: center;
    padding: 0 16px;
  }
  .head {
    height: 34px;
    color: var(--ink-3);
    font-size: var(--t-micro);
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .head button {
    color: inherit;
    align-self: stretch;
    text-align: left;
  }
  .head .amt {
    text-align: right;
  }
  @media (hover: hover) and (pointer: fine) {
    .head button:hover {
      color: var(--ink);
    }
  }
  .vl {
    grid-row: 3;
    min-height: 0;
    transition: opacity var(--d-quick) ease;
  }
  .note {
    padding: 18px 16px;
    color: var(--ink-2);
  }
  .r {
    position: relative;
    height: 50px;
    border-radius: 18px;
    font-size: var(--t-label);
  }
  /* A straight hairline, inset to the text; selection is a rounded fill, hover lifts the row. */
  .r::after {
    content: '';
    position: absolute;
    left: 16px;
    right: 16px;
    bottom: 0;
    height: 1px;
    background: var(--line);
  }
  .r.on {
    background: var(--well);
  }
  @media (hover: hover) {
    .r:hover::after,
    .r.on::after {
      opacity: 0;
    }
  }
  .d {
    color: var(--ink-3);
    white-space: nowrap;
  }
  .t {
    text-align: left;
    font-size: var(--t-body);
    font-weight: 560;
    min-height: 44px;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    line-height: 1.25;
    align-content: center;
  }
  .cat {
    display: flex;
    align-items: center;
    gap: 7px;
    color: var(--ink-2);
    line-height: 1.2;
    min-width: 0;
  }
  .cat i {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    flex: none;
  }
  .st :global(.st) {
    height: 26px;
  }
  .file {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 30px;
    color: var(--ink-2);
    white-space: nowrap;
  }
  .amt {
    text-align: right;
    font-weight: 560;
    white-space: nowrap;
  }
  @container (max-width: 1000px) {
    .head,
    .r {
      grid-template-columns: 90px minmax(0, 1fr) 190px 92px 108px;
    }
    .cat {
      display: none;
    }
  }
  @container (max-width: 720px) {
    .head,
    .r {
      grid-template-columns: 80px minmax(0, 1fr) 104px;
    }
    .st,
    .src {
      display: none;
    }
  }
</style>
