<script lang="ts">
  // Every row of one imported file: the original text beside what was read, or why it was not.
  // A row that did not get in can be corrected into a new file, which goes through the same
  // guided import. The original file is never altered.
  import { untrack } from 'svelte';
  import { call } from '../api/client';
  import type { EvidenceRow, ImportDetail, ImportRow, RowOutcome } from '../api/types';
  import { openRef, surface } from '../evidence/open';
  import { count, day, money, plural } from '../format';
  import { closeLayer, openLayer } from '../stage/layers.svelte';
  import { app } from '../state/app.svelte';
  import { problem, say } from '../state/toast.svelte';
  import Button from '../ui/Button.svelte';
  import SheetFrame from '../ui/SheetFrame.svelte';
  import Segmented from '../ui/Segmented.svelte';
  import Outcome from './Outcome.svelte';
  import Virtual from './Virtual.svelte';
  import { breakable, kinds, outcomes } from './labels';
  import { take } from './intake.svelte';
  import { fileSource } from './queue.svelte';

  let { batch, focus }: { batch: number; focus?: number } = $props();

  let filter = $state('all'),
    search = $state('');
  let info = $state.raw<ImportDetail | null>(null),
    rows = $state.raw<ImportRow[]>([]),
    error = $state(''),
    busy = false,
    turn = 0;
  let read = $state.raw(new Map<string, EvidenceRow>());
  let list: Virtual<ImportRow> | undefined = $state(),
    active = $state(0);
  /** Corrections being written, by source row id: the cell values the owner will import. */
  let fixes = $state<Record<number, string[]>>({});

  const fixable = (o: RowOutcome) => o === 'rejected' || o === 'needs_review';

  async function load(cursor: string | null) {
    const business = app.business?.id;
    if (!business || (cursor && busy)) return;
    const mine = cursor ? turn : ++turn;
    busy = true;
    try {
      const r = await call('import_get', {
        business_id: business,
        batch_id: batch,
        outcome: filter === 'all' ? null : (filter as RowOutcome),
        search: search.trim() || null,
        page: { cursor, limit: 200 },
        from_source_row: !cursor && filter === 'all' && !search ? (focus ?? null) : null,
      });
      if (mine !== turn) return;
      info = r;
      rows = cursor ? [...rows, ...r.rows] : r.rows;
      error = '';
      void readAs(r.rows, mine);
      if (!cursor) {
        list?.rewind();
        const at = focus ? rows.findIndex((x) => x.source.source_row_id === focus) : -1;
        if (at >= 0) void list?.reveal(at);
      }
    } catch (e) {
      if (mine === turn) error = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }
  /** What each accepted row became, straight from the records. */
  async function readAs(found: ImportRow[], mine: number) {
    const business = app.business?.id;
    const refs = found.flatMap((r) => (r.record ? [r.record] : []));
    if (!business || !refs.length) return;
    try {
      const r = await call('rows_query', {
        business_id: business,
        query: { set: 'records', refs },
        page: { limit: 500 },
      });
      if (mine !== turn) return;
      const next = new Map(read);
      for (const e of r.rows) next.set(e.ref.kind + e.ref.id, e);
      read = next;
    } catch {
      // The row still shows its original text.
    }
  }
  let timer: ReturnType<typeof setTimeout>;
  $effect(() => {
    void app.version;
    void filter;
    void search;
    clearTimeout(timer);
    untrack(() => (timer = setTimeout(() => void load(null), search ? 200 : 0)));
    return () => clearTimeout(timer);
  });
  const more = () => {
    if (info?.next_cursor && !busy) void load(info.next_cursor);
  };

  const selected = $derived(rows[active] ?? null);
  const draft = $derived(selected ? fixes[selected.source.source_row_id] : undefined);
  const columns = $derived(rows[0]?.raw.map((f) => f.field) ?? []);
  const fixing = $derived(Object.keys(fixes).length);
  const options = $derived.by(() => {
    const c = info?.batch.counts;
    return [
      { id: 'all', label: c ? `All ${count(c.total)}` : 'All' },
      { id: 'accepted', label: c ? `Accepted ${count(c.accepted)}` : 'Accepted' },
      { id: 'needs_review', label: c ? `Review ${count(c.needs_review)}` : 'Review' },
      { id: 'rejected', label: c ? `Rejected ${count(c.rejected)}` : 'Rejected' },
      { id: 'duplicate', label: c ? `Duplicate ${count(c.duplicate)}` : 'Duplicate' },
    ];
  });
  // The file's own values and what was read from them, field by field.
  const fields = {
    date: /date|posted|paid on/i,
    text: /desc|payee|name|memo|customer|vendor|item/i,
    amount: /amount|total|net|gross|debit|credit/i,
  };
  const original = (r: ImportRow, kind: keyof typeof fields) =>
    r.raw.find((f) => f.value && fields[kind].test(f.field))?.value ?? '';
  const readOf = (r: ImportRow) => (r.record ? read.get(r.record.kind + r.record.id) : undefined);
  const plain = (v: string) => v.toLowerCase().replace(/\s+/g, ' ').trim();
  const isoOf = (v: string) => {
    const m = v.match(/^(\d{1,2})\/(\d{1,2})\/(\d{4})/);
    return m ? `${m[3]}-${m[1]!.padStart(2, '0')}-${m[2]!.padStart(2, '0')}` : v.slice(0, 10);
  };
  function cellsOf(r: ImportRow) {
    const e = readOf(r);
    const date = original(r, 'date'),
      text =
        original(r, 'text') ||
        r.raw
          .map((f) => f.value)
          .filter(Boolean)
          .join(', '),
      amount = original(r, 'amount');
    // A comparison only, to mark what was read differently. No amount is worked out here.
    const figure = Number(amount.replace(/[$,\s()]/g, ''));
    return [
      {
        name: 'date',
        was: date,
        now: e?.date ? day(e.date, app.business?.as_of_date ?? undefined) : '',
        // A row can state several dates (billed, due); any of them counts as the one read.
        differs: !!e?.date && !!date && !r.raw.some((f) => fields.date.test(f.field) && isoOf(f.value) === e.date),
      },
      {
        name: 'text',
        was: text,
        now: e ? e.description : (r.reasons[0]?.message ?? (r.record ? 'Saved' : 'No record of its own')),
        differs: !!e && !!original(r, 'text') && !plain(e.description).includes(plain(text)),
      },
      {
        name: 'amount',
        was: amount,
        now: e ? money(e.amount) : '',
        differs: !!e && !!amount && Math.round(Math.abs(figure) * 100) !== Math.abs(e.amount.minor),
      },
    ];
  }

  const cells = (r: ImportRow) => r.raw.map((f) => f.value);
  const correct = (r: ImportRow) => (fixes[r.source.source_row_id] = cells(r));
  const leave = (r: ImportRow) => {
    const next = { ...fixes };
    delete next[r.source.source_row_id];
    fixes = next;
  };
  const correctAll = () => {
    for (const r of rows) if (fixable(r.outcome)) fixes[r.source.source_row_id] ??= cells(r);
  };

  async function importFixes(e: Event) {
    const from = surface(e);
    const quote = (v: string) => (/[",\n\r]/.test(v) || v !== v.trim() ? `"${v.replace(/"/g, '""')}"` : v);
    const text = [columns, ...Object.values(fixes)].map((r) => r.map(quote).join(',')).join('\n') + '\n';
    const stem = (info?.batch.file_name ?? 'file').replace(/\.[^.]+$/, '');
    try {
      const source = await fileSource(new File([text], `${stem} corrections.csv`));
      closeLayer();
      await take([source], from);
      say(`${plural(fixing, 'corrected row')} ready to check. The original file is unchanged.`);
    } catch (err) {
      problem(err);
    }
  }
  async function undo(e: Event) {
    try {
      openLayer(surface(e), (await import('./UndoSheet.svelte')).default, { batch }, 'Undo import');
    } catch (err) {
      problem(err);
    }
  }
</script>

<SheetFrame
  title={info ? breakable(info.batch.file_name) : 'Rows'}
  sub={info
    ? `${kinds[info.batch.source_kind]}, ${plural(info.batch.counts.total, 'row')}. ${
        info.batch.status === 'undone'
          ? 'This import was undone.'
          : `Imported ${day(info.batch.committed_at ?? '', app.business?.as_of_date ?? undefined)}.`
      }`
    : ''}
  ready={!!info || !!error}
  side={selected ? detail : undefined}
  fill
>
  {#snippet lead()}
    <div class="tools">
      <Segmented size="s" label="Show rows by outcome" {options} bind:value={filter} />
      <input
        autocomplete="off"
        class="field"
        type="search"
        placeholder="Search the original text"
        aria-label="Search rows"
        bind:value={search}
      />
    </div>
  {/snippet}
  <div class="list">
    <div class="head" aria-hidden="true">
      <span>Row</span><span>Date</span><span>Description</span><span class="amt">Amount</span><span></span>
    </div>
    {#if error}<p class="note" role="alert">{error}</p>
    {:else if info && !rows.length}
      <p class="note">
        {search || filter !== 'all'
          ? `No ${filter === 'all' ? '' : outcomes[filter as RowOutcome].label.toLowerCase() + ' '}rows match.`
          : 'This file has no rows.'}
      </p>
    {/if}
    <div class="vl">
      <Virtual
        bind:this={list}
        items={rows}
        height={58}
        label="Rows"
        bind:active
        key={(r) => r.source.source_row_id}
        onend={more}
      >
        {#snippet row(r: ImportRow, i: number, on: boolean)}
          <button
            class={['r hov', on && 'on']}
            data-open
            aria-current={on}
            tabindex={on ? 0 : -1}
            onclick={() => (active = i)}
          >
            <span class="num rn">{count(r.source.row_number)}</span>
            {#each cellsOf(r) as c (c.name)}
              <span class={['cell', c.name, c.differs && 'differs']}>
                <small>{c.was}</small>
                <span title={c.differs ? 'Read differently from the file' : undefined}>{c.now}</span>
              </span>
            {/each}
            <span>
              {#if fixes[r.source.source_row_id]}<small class="mark">Being corrected</small>{:else}<Outcome
                  outcome={r.outcome}
                />{/if}
            </span>
          </button>
        {/snippet}
      </Virtual>
    </div>
  </div>
  {#snippet footer()}
    {#if info?.batch.status === 'committed'}<Button size="s" tone="quiet" onclick={undo}>Undo this import</Button>{/if}
    <span class="grow"></span>
    {#if fixing}
      <Button size="s" onclick={() => (fixes = {})}>Discard corrections</Button>
      <Button tone="dark" onclick={importFixes}>Check {plural(fixing, 'corrected row')}</Button>
    {:else if (filter === 'rejected' || filter === 'needs_review') && rows.length && info?.batch.status === 'committed'}
      <Button size="s" onclick={correctAll}>Correct all {count(rows.length)} shown</Button>
    {/if}
  {/snippet}
</SheetFrame>

{#snippet detail()}
  <div class="detail well" role="group" aria-label="Selected row">
    {#if selected}
      <div class="dh">
        <h2>Row {count(selected.source.row_number)}</h2>
        <Outcome outcome={selected.outcome} />
      </div>
      {#each selected.reasons as r}<p class="why">{r.message}</p>{/each}
      <dl>
        {#each selected.raw as f, i (i)}
          <dt>{f.field}</dt>
          <dd>
            {#if draft}<input
                autocomplete="off"
                class="field"
                aria-label={f.field}
                bind:value={fixes[selected.source.source_row_id]![i]}
              />
            {:else}{f.value || '—'}{/if}
          </dd>
        {/each}
      </dl>
      <div class="acts">
        {#if draft}<Button size="s" onclick={() => leave(selected)}>Leave this row out</Button>
        {:else if fixable(selected.outcome) && info?.batch.status === 'committed'}
          <Button size="s" tone="dark" onclick={() => correct(selected)}>Correct this row</Button>
        {/if}
        {#if selected.record}<Button
            size="s"
            icon="open"
            onclick={(e) => openRef(surface(e), selected.record!, `Row ${selected.source.row_number}`)}
          >
            Open the record
          </Button>{/if}
      </div>
      {#if selected.outcome === 'duplicate'}<p class="dim">
          This line is already in your records, so it is not counted twice.
        </p>{/if}
    {/if}
  </div>
{/snippet}

<style>
  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: center;
    justify-content: space-between;
    margin-top: 14px;
  }
  .tools :global(.seg) {
    flex-wrap: wrap;
  }
  .tools input {
    width: 230px;
    height: 34px;
    border-radius: 99px;
  }
  .list {
    flex: 1;
    display: grid;
    grid-template-rows: auto auto minmax(0, 1fr);
    min-height: 320px;
    container-type: inline-size;
  }
  .head,
  .r {
    display: grid;
    grid-template-columns: 44px 92px minmax(0, 1fr) 100px 124px;
    gap: 12px;
    align-items: center;
    padding: 0 14px;
  }
  .head {
    padding-block: 4px 6px;
    color: var(--ink-3);
    font-size: var(--t-micro);
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .amt,
  .amount {
    text-align: right;
  }
  .vl {
    grid-row: 3;
    min-height: 0;
  }
  .note {
    padding: 18px 14px;
    color: var(--ink-2);
  }
  .r {
    position: relative;
    width: 100%;
    height: 56px;
    border-radius: 18px;
    font-size: var(--t-label);
    text-align: left;
    outline-offset: -2px;
  }
  .r::after {
    content: '';
    position: absolute;
    left: 14px;
    right: 14px;
    bottom: 0;
    height: 1px;
    background: var(--line);
  }
  .r.on {
    background: var(--well);
  }
  .r.on::after {
    opacity: 0;
  }
  .rn {
    color: var(--ink-3);
  }
  .cell {
    display: grid;
    min-width: 0;
    line-height: 1.35;
    font-variant-numeric: tabular-nums;
  }
  .cell > * {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-height: 1.35em;
  }
  .cell small {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  /* What was read differently from the file is marked, with a shape as well as a fill. */
  .differs > span {
    font-weight: 600;
    text-decoration: underline dotted;
    text-underline-offset: 3px;
  }
  .mark {
    font-size: var(--t-micro);
    font-weight: 600;
  }
  @container (max-width: 640px) {
    .head,
    .r {
      grid-template-columns: 34px 74px minmax(0, 1fr) 84px;
    }
    .r > :last-child,
    .head > :last-child {
      display: none;
    }
  }
  .detail {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .dh {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
  }
  h2 {
    font-size: var(--t-title);
    font-weight: 600;
  }
  .why {
    font-weight: 560;
  }
  .dim {
    color: var(--ink-2);
    font-size: var(--t-label);
  }
  dl {
    margin: 0;
    display: grid;
    gap: 1px;
  }
  dt {
    color: var(--ink-3);
    font-size: var(--t-micro);
    margin-top: 7px;
    overflow-wrap: anywhere;
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
  }
  dd input {
    height: 34px;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
