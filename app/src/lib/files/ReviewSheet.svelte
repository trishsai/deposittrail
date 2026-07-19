<script lang="ts">
  // Every row of one imported file: the original text beside what was read, or why it was not.
  // A row that did not get in can be corrected into a new file, which goes through the same
  // guided import. The original file is never altered.
  import './forms.css';
  import { untrack } from 'svelte';
  import { call } from '../api/client';
  import type { EvidenceRow, ImportDetail, ImportRow, RowOutcome } from '../api/types';
  import { openRef, surface } from '../evidence/open';
  import { count, day, money, plural } from '../format';
  import { closeLayer, openLayer } from '../stage/layers.svelte';
  import { app } from '../state/app.svelte';
  import { problem, say } from '../state/toast.svelte';
  import Button from '../ui/Button.svelte';
  import Panel from '../ui/Panel.svelte';
  import Segmented from '../ui/Segmented.svelte';
  import Outcome from './Outcome.svelte';
  import Virtual from './Virtual.svelte';
  import { breakable, clip, kinds, outcomes } from './labels';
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
  const short = (r: ImportRow) =>
    clip(
      r.raw
        .map((f) => f.value)
        .filter((v) => v && !/^X{3,}\d*$/.test(v))
        .join('  ·  '),
      58,
    );
  const readLine = (r: ImportRow) => {
    const e = r.record && read.get(r.record.kind + r.record.id);
    if (!e) return r.reasons[0] ? clip(r.reasons[0].message, 58) : r.record ? 'Saved' : 'No record of its own';
    return clip(
      [e.date ? day(e.date, app.business?.as_of_date ?? undefined) : '', money(e.amount), e.description]
        .filter(Boolean)
        .join('  ·  '),
      58,
    );
  };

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

<div class="review">
  <Panel class="lead" r={40} fill="var(--satin)" edge="var(--ring-soft)">
    <h1>{info ? breakable(info.batch.file_name) : 'Rows'}</h1>
    {#if info}
      <p>
        {kinds[info.batch.source_kind]}, {plural(info.batch.counts.total, 'row')}. {info.batch.status === 'undone'
          ? 'This import was undone.'
          : `Imported ${day(info.batch.committed_at ?? '', app.business?.as_of_date ?? undefined)}.`}
      </p>
    {/if}
    <div class="tools">
      <Segmented size="s" label="Show rows by outcome" {options} bind:value={filter} />
      <input
        class="input"
        type="search"
        placeholder="Search the original text"
        aria-label="Search rows"
        bind:value={search}
      />
    </div>
  </Panel>

  <div class="split">
    <div class="list">
      <div class="head" aria-hidden="true">
        <span>Row</span><span>Original text</span><span>Read as, or why not</span><span></span>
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
              class={['r', on && 'on']}
              data-open
              aria-current={on}
              tabindex={on ? 0 : -1}
              onclick={() => (active = i)}
            >
              <span class="num rn">{count(r.source.row_number)}</span>
              <span class="orig">{short(r)}</span>
              <span class="as">{readLine(r)}</span>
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

    <aside class="detail" aria-label="Selected row">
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
                  class="input"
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
    </aside>
  </div>

  <footer>
    {#if info?.batch.status === 'committed'}<Button size="s" tone="quiet" onclick={undo}>Undo this import</Button>{/if}
    <span class="grow"></span>
    {#if fixing}
      <Button size="s" onclick={() => (fixes = {})}>Discard corrections</Button>
      <Button tone="dark" onclick={importFixes}>Check {plural(fixing, 'corrected row')}</Button>
    {:else if (filter === 'rejected' || filter === 'needs_review') && rows.length && info?.batch.status === 'committed'}
      <Button size="s" onclick={correctAll}>Correct all {count(rows.length)} shown</Button>
    {/if}
  </footer>
</div>

<style>
  .review {
    height: 100%;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr) auto;
    gap: 8px;
    padding: 12px 14px 12px 12px;
  }
  .review :global(.lead) {
    padding: 22px 84px 18px 30px;
  }
  h1 {
    font-size: 1.625rem;
    font-weight: 600;
    letter-spacing: -0.03em;
    line-height: 1.15;
    overflow-wrap: anywhere;
  }
  .review :global(.lead > p) {
    color: var(--ink-2);
    margin-top: 4px;
  }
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
  .split {
    display: grid;
    grid-template-columns: minmax(0, 1fr) clamp(250px, 30%, 340px);
    gap: 12px;
    min-height: 0;
  }
  .list {
    display: grid;
    grid-template-rows: auto auto minmax(0, 1fr);
    min-height: 0;
    padding: 0 4px 0 10px;
    container-type: inline-size;
  }
  .head,
  .r {
    display: grid;
    grid-template-columns: 56px minmax(0, 1fr) minmax(0, 1fr) 132px;
    gap: 12px;
    align-items: center;
  }
  .head {
    padding: 4px 14px 6px;
    color: var(--ink-3);
    font-size: var(--t-micro);
    box-shadow: inset 0 -1px 0 var(--line);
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
    width: 100%;
    height: 56px;
    padding: 0 14px;
    border-radius: 18px;
    font-size: var(--t-label);
    box-shadow: inset 0 -1px 0 var(--line);
    outline-offset: -2px;
  }
  .r.on {
    background: var(--sheet-2);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .rn {
    color: var(--ink-3);
  }
  .orig,
  .as {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    line-height: 1.35;
  }
  .as {
    color: var(--ink-2);
  }
  .mark {
    font-size: var(--t-micro);
    font-weight: 600;
  }
  @container (max-width: 640px) {
    .head,
    .r {
      grid-template-columns: 44px minmax(0, 1fr) 128px;
    }
    .head span:nth-child(3),
    .as {
      display: none;
    }
  }
  .detail {
    overflow: auto;
    padding: 18px 20px;
    border-radius: var(--r-tile);
    background: var(--well);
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
    font-size: 1.125rem;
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
  footer {
    display: flex;
    gap: 10px;
    align-items: center;
    padding: 2px 16px;
    min-height: 44px;
  }
  .grow {
    flex: 1;
  }
</style>
