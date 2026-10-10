<script lang="ts">
  // The guided import: one surface, four moments. Earlier moments stay on screen as summaries.
  import { tick } from 'svelte';
  import type { DateOrder, ParseOptions, RecordCount, SourceKind } from '../api/types';
  import { count, day, plural } from '../format';
  import { surface } from '../evidence/open';
  import { closeLayer, openLayer, sheetShape } from '../stage/layers.svelte';
  import { goto } from '../stage/navigate.svelte';
  import { app } from '../state/app.svelte';
  import { problem } from '../state/toast.svelte';
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';
  import Panel from '../ui/Panel.svelte';
  import Segmented from '../ui/Segmented.svelte';
  import Outcome from './Outcome.svelte';
  import { breakable, clip, isPdfKind, kinds, sureness } from './labels';
  import {
    advance,
    cancel,
    commit,
    current,
    open,
    preview,
    queue,
    read,
    skip,
    unmapped,
    type Item,
  } from './queue.svelte';
  import { edges } from '../design/edges';

  let { close }: { close: () => void } = $props();

  const item = $derived(current());
  // Nothing queued is one sentence, so it takes a small sheet.
  sheetShape(() => ({ size: item ? 'large' : 'small', fill: !!item, ready: true }));
  const insp = $derived(item?.inspection ?? null);
  const pdf = $derived(
    !!insp && isPdfKind(insp.detected === 'unknown' ? 'pdf_invoice' : insp.detected) && !insp.delimiter,
  );
  const bankish = $derived(item?.kind === 'bank_csv' || item?.kind === 'card_csv');
  const processorish = $derived(item?.kind === 'generic');
  const kindList = $derived(
    (Object.keys(kinds) as SourceKind[]).filter((k) => k !== 'unknown' && isPdfKind(k) === pdf),
  );
  const ambiguous = $derived(insp?.warnings.find((w) => w.code === 'ambiguous_dates'));
  const notes = $derived(
    insp?.warnings.filter((w) => !['ambiguous_dates', 'already_imported', 'uncertain_column'].includes(w.code)) ?? [],
  );
  const missing = $derived(item ? unmapped(item) : []);
  const problems = $derived(item?.preview?.rows.filter((r) => r.outcome !== 'accepted') ?? []);
  const samples = $derived(item?.preview?.rows.filter((r) => r.outcome === 'accepted').slice(0, 3) ?? []);
  const columnAt = (c: string | null | undefined) => (c && insp ? insp.columns.indexOf(c) : -1);
  const values = (c: string | null | undefined) => {
    const i = columnAt(c);
    if (i < 0) return [];
    return [...new Set(insp!.preview_rows.map((r) => r[i] ?? '').filter(Boolean))].slice(0, 3);
  };
  const accounts = $derived(
    (app.detail?.accounts ?? []).filter((a) =>
      item?.kind === 'card_csv' ? a.kind === 'credit_card' : ['checking', 'savings', 'cash'].includes(a.kind),
    ),
  );
  let newAccount = $state(false);
  const accountChoice = $derived(
    newAccount ? 'new' : item?.options.account_id != null ? String(item.options.account_id) : '',
  );

  let body: HTMLElement | undefined = $state();
  async function go(step: Item['step']) {
    if (!item) return;
    item.step = step;
    if (step === 3 && !item.preview) await preview(item);
    await tick();
    body?.querySelector<HTMLElement>(`[data-step="${step}"]`)?.scrollIntoView({ block: 'start' });
  }

  function reread(change: { kind?: SourceKind; options?: ParseOptions }) {
    if (!item) return;
    const options: ParseOptions = {
      header_row: item.options.header_row,
      delimiter: item.options.delimiter,
      encoding: item.options.encoding,
      ...change.options,
    };
    if (change.kind) item.chosen = true;
    void read(item, { kind: change.kind ?? item.kind, options });
  }
  function set<K extends keyof ParseOptions>(key: K, value: ParseOptions[K]) {
    if (!item) return;
    item.options[key] = value;
    item.preview = null;
  }
  function account(v: string) {
    if (!item) return;
    newAccount = v === 'new';
    set('account_id', v && v !== 'new' ? Number(v) : null);
    if (v !== 'new') set('account_name', null);
  }

  const changes = (before: RecordCount[], after: RecordCount[]) =>
    after
      .map((c) => ({ label: c.label, was: before.find((b) => b.label === c.label)?.count ?? 0, now: c.count }))
      .filter((c) => c.now !== c.was && c.label !== 'Imported files');

  const places: Partial<Record<SourceKind, [string, string][]>> = {
    bank_csv: [
      ['in', 'Money in'],
      ['cash', 'Cash calendar'],
    ],
    card_csv: [
      ['out', 'Money out'],
      ['subs', 'Subscriptions'],
    ],
    square_transactions: [
      ['in', 'Money in'],
      ['fees', 'Fee X-ray'],
    ],
    square_transfers: [['in', 'Money in']],
    stripe_balance: [
      ['in', 'Money in'],
      ['fees', 'Fee X-ray'],
    ],
    stripe_payouts: [['in', 'Money in']],
    stripe_disputes: [['disp', 'Disputes']],
    invoices: [['recv', 'Receivables']],
    customer_payments: [['recv', 'Receivables']],
    vendor_bills: [['out', 'Money out']],
    vendor_bill_lines: [['out', 'Money out']],
    vendor_credits: [['out', 'Money out']],
    purchase_orders: [['out', 'Money out']],
    receiving: [['out', 'Money out']],
    pdf_invoice: [['out', 'Money out']],
    pdf_statement: [['fees', 'Fee X-ray']],
    pdf_contract: [['fees', 'Fee X-ray']],
    generic: [['fees', 'Fee X-ray']],
  };
  function visit(id: string) {
    closeLayer();
    void goto(id);
  }

  async function sheet(e: Event, kind: 'rows' | 'pdf' | 'undo') {
    const from = surface(e, '.moment');
    const s = item?.summary;
    if (!s || !item) return;
    try {
      if (kind === 'undo') {
        const undone = item;
        openLayer(
          from,
          (await import('./UndoSheet.svelte')).default,
          { batch: s.batch_id, ondone: () => (undone.undone = true) },
          'Undo import',
        );
      } else if (kind === 'pdf')
        openLayer(
          from,
          (await import('./PdfSheet.svelte')).default,
          { file: s.file_id, name: item.name },
          'Check values',
        );
      else openLayer(from, (await import('./ReviewSheet.svelte')).default, { batch: s.batch_id }, 'Imported rows');
    } catch (err) {
      problem(err);
    }
  }

  const allDone = $derived(
    queue.items.length > 0 && queue.items.every((i) => ['done', 'skipped', 'failed'].includes(i.phase)),
  );
  let summaryOpen = $state(false);
  const showSummary = $derived(allDone && queue.items.length > 1 && summaryOpen);
  const hasNext = $derived(queue.items.some((i, n) => n > queue.at && !['done', 'skipped'].includes(i.phase)));
  const word: Record<Item['phase'], string> = {
    waiting: 'Waiting',
    reading: 'Reading',
    ready: 'Needs you',
    importing: 'Importing',
    done: 'Imported',
    failed: 'Not imported',
    skipped: 'Skipped',
  };
</script>

<div class={['imp', !item && 'empty']}>
  <Panel class="lead" r={36} fill="var(--satin)" edge="var(--ring-soft)">
    {#if !item}
      <h1>Nothing to import</h1>
      <p>Drop files anywhere in the window, or add them from Records.</p>
    {:else if showSummary}
      <h1>{plural(queue.items.length, 'file')} finished</h1>
      <p>{plural(queue.items.filter((i) => i.phase === 'done').length, 'file')} imported.</p>
    {:else}
      <h1>{breakable(item.name)}</h1>
      <p>
        {#if queue.items.length > 1}File {queue.at + 1} of {queue.items.length}.
        {/if}
        {#if insp}{kinds[item.kind]}, {plural(insp.total_rows, pdf ? 'value' : 'row')}{insp.page_count
            ? `, ${plural(insp.page_count, 'page')}`
            : ''}.{:else}{word[item.phase]}.{/if}
      </p>
    {/if}
    {#if queue.items.length > 1}
      <ol class="chips" aria-label="Files in this import">
        {#each queue.items as q, n (q.id)}<li>
            <button
              class={['chip', n === queue.at && !showSummary && 'on']}
              aria-current={n === queue.at && !showSummary ? 'step' : undefined}
              onclick={() => ((summaryOpen = false), void open(n))}
            >
              <Icon name={q.phase === 'done' ? 'check' : q.phase === 'failed' ? 'x' : 'invoice'} size={13} w={2} />
              <span>{clip(q.name, 28)}</span><small>{word[q.phase]}</small>
            </button>
          </li>{/each}
      </ol>
    {/if}
  </Panel>

  <div class="scroll" bind:this={body} {@attach edges}>
    {#if showSummary}
      <section class="moment">
        <ul class="sum">
          {#each queue.items as q, n (q.id)}<li>
              <button onclick={() => ((summaryOpen = false), void open(n))}>
                <b>{breakable(q.name)}</b>
                <span>
                  {#if q.summary && !q.undone}{plural(q.summary.counts.accepted, 'row')} accepted{q.summary.counts
                      .needs_review
                      ? `, ${count(q.summary.counts.needs_review)} to review`
                      : ''}{q.summary.counts.rejected ? `, ${count(q.summary.counts.rejected)} rejected` : ''}{q.summary
                      .counts.duplicate
                      ? `, ${count(q.summary.counts.duplicate)} already here`
                      : ''}{:else if q.undone}Imported, then undone{:else}{q.error || word[q.phase]}{/if}
                </span>
              </button>
            </li>{/each}
        </ul>
      </section>
    {:else if item?.phase === 'reading'}
      <p class="wait" role="status">Reading the file. Nothing is saved yet.</p>
    {:else if item?.phase === 'failed'}
      <section class="moment bad" role="alert">
        <h2>This file was not imported</h2>
        <p>{item.error}</p>
        <p class="dim">Nothing was saved. Export it again, or choose another file.</p>
      </section>
    {:else if item?.phase === 'skipped'}
      <section class="moment">
        <h2>Skipped</h2>
        <p class="dim">Nothing was saved from this file.</p>
      </section>
    {:else if item && insp}
      <!-- 1. What this file is -->
      <section class="moment" data-step="1">
        <header>
          <span class="n">1</span>
          <h2>What this file is</h2>
          {#if item.step > 1 && item.step < 4}<Button size="s" onclick={() => go(1)}>Change</Button>{/if}
        </header>
        {#if item.step === 1}
          {#if insp.duplicate_of}
            <p class="flag" role="status">
              <Icon name="repeat" size={16} w={2} />
              <span>
                These exact contents were imported on {day(
                  insp.duplicate_of.imported_at,
                  app.business?.as_of_date ?? undefined,
                )}
                as {breakable(insp.duplicate_of.file_name)}. Undo that import first if you want it again.
              </span>
            </p>
          {/if}
          <div class="grid">
            <label class="field">
              Type
              <select value={item.kind} onchange={(e) => reread({ kind: e.currentTarget.value as SourceKind })}>
                {#if item.kind === 'unknown'}<option value="unknown">Not recognized</option>{/if}
                {#each kindList as k (k)}<option value={k}>{kinds[k]}</option>{/each}
              </select>
            </label>
            {#if !pdf}
              <label class="field">
                Column names are on
                <select
                  value={String(item.options.header_row ?? 1)}
                  onchange={(e) => reread({ options: { header_row: Number(e.currentTarget.value) } })}
                >
                  <option value="0">No header row</option>
                  {#each { length: 10 } as _, i}<option value={String(i + 1)}>Line {i + 1}</option>{/each}
                </select>
              </label>
              <label class="field">
                Text encoding
                <select
                  value={item.options.encoding ?? 'utf-8'}
                  onchange={(e) => reread({ options: { encoding: e.currentTarget.value } })}
                >
                  <option value="utf-8">UTF-8</option>
                  <option value="windows-1252">Windows 1252</option>
                  <option value="utf-16le">UTF-16</option>
                  <option value="utf-16be">UTF-16 big endian</option>
                </select>
              </label>
              <label class="field">
                Columns split by
                <select
                  value={item.options.delimiter ?? ','}
                  onchange={(e) => reread({ options: { delimiter: e.currentTarget.value } })}
                >
                  <option value=",">Comma</option>
                  <option value=";">Semicolon</option>
                  <option value={'\t'}>Tab</option>
                  <option value="|">Vertical bar</option>
                </select>
              </label>
            {/if}
          </div>
          <p class="why">
            <b>{item.chosen ? 'Your choice' : sureness(insp.confidence_ppm)}.</b>
            {insp.reasons.join(' ')}
          </p>
          {#each notes as w}<p class="flag"><Icon name="gap" size={16} w={2} /><span>{w.message}</span></p>{/each}
        {:else}
          <p class="line">
            {kinds[item.kind]}. {item.chosen ? 'Your choice' : sureness(insp.confidence_ppm)}.{pdf
              ? ''
              : ` Column names on line ${item.options.header_row ?? 1}.`}
          </p>
        {/if}
      </section>

      <!-- 2. Columns -->
      {#if item.step >= 2}
        <section class="moment" data-step="2">
          <header>
            <span class="n">2</span>
            <h2>{pdf ? 'What was read' : 'How columns map'}</h2>
            {#if item.step === 3}<Button size="s" onclick={() => go(2)}>Change</Button>{/if}
          </header>
          {#if item.step === 2 && pdf}
            {#if insp.preview_rows.length}
              <dl class="read">
                {#each insp.preview_rows as [label, value]}<dt>{label}</dt>
                  <dd>{value}</dd>{/each}
              </dl>
              <p class="dim">Nothing is confirmed yet. After importing you check each value against the page.</p>
            {:else}<p class="dim">No values could be read. The page is still kept as a record.</p>{/if}
          {:else if item.step === 2}
            {#if ambiguous && !item.options.date_order}
              <div class="ask" role="group" aria-label="Date order">
                <p><b>One question about dates.</b> {ambiguous.message}</p>
                <Segmented
                  label="Date order"
                  options={[
                    { id: 'mdy', label: 'Month first' },
                    { id: 'dmy', label: 'Day first' },
                  ]}
                  value={item.options.date_order ?? ''}
                  onchange={(v) => set('date_order', v as DateOrder)}
                />
              </div>
            {:else if ambiguous}
              <p class="line">
                Dates are read {item.options.date_order === 'dmy' ? 'day first' : 'month first'}.
                <button class="link" onclick={() => set('date_order', null)}>Ask again</button>
              </p>
            {/if}
            <div class="map" role="table" aria-label="Columns in your file and the fields they become">
              <div class="mh" role="row">
                <span role="columnheader">In your file</span><span></span><span role="columnheader">Becomes</span>
              </div>
              {#each insp.mapping as m (m.field)}
                {const col = $derived(item.mapping[m.field])}
                {const changed = $derived(col !== m.column)}
                <div class="mr" role="row">
                  <div role="cell" class="src">
                    <select
                      class="field"
                      aria-label="Column for {m.label}"
                      value={col ?? ''}
                      onchange={(e) => ((item.mapping[m.field] = e.currentTarget.value || null), (item.preview = null))}
                    >
                      <option value="">Not in this file</option>
                      {#each insp.columns as c, i (i)}<option value={c}>{c || `Column ${i + 1}`}</option>{/each}
                    </select>
                    {#if values(col).length}<span class="eg num">
                        {values(col)
                          .map((v) => clip(v, 36))
                          .join(';  ')}
                      </span>{/if}
                  </div>
                  <span
                    class={['wire', col ? (changed || m.confidence_ppm >= 850_000 ? 'sure' : 'maybe') : 'none']}
                    aria-hidden="true"
                  ></span>
                  <div role="cell" class="dst">
                    <b>
                      {m.label}{#if m.required}{' '}<small>required</small>{/if}
                    </b>
                    <span>{m.help}</span>
                    <em class={[!col && m.required && 'need']}>
                      {changed
                        ? col
                          ? 'Your choice'
                          : 'Left out'
                        : col
                          ? sureness(m.confidence_ppm)
                          : m.required
                            ? 'Choose a column'
                            : 'Not in this file'}
                    </em>
                    {#if !changed && m.alternatives.length && m.confidence_ppm < 950_000}
                      <span class="alts">
                        Or
                        {#each m.alternatives.slice(0, 3) as a}<button
                            class="alt press"
                            onclick={() => ((item.mapping[m.field] = a.column), (item.preview = null))}
                          >
                            {a.column}
                          </button>{/each}
                      </span>
                    {/if}
                  </div>
                </div>
              {/each}
            </div>
          {:else}
            <p class="line">
              {pdf
                ? `${plural(insp.total_rows, 'value')} read.`
                : `${plural(Object.values(item.mapping).filter(Boolean).length, 'column')} matched to fields.`}
            </p>
          {/if}
        </section>
      {/if}

      <!-- 3. What will happen -->
      {#if item.step >= 3}
        <section class="moment" data-step="3">
          <header>
            <span class="n">3</span>
            <h2>What will happen</h2>
          </header>
          {#if item.step === 3}
            {#if item.previewing}<p class="dim" role="status">Trying every row. Nothing is saved.</p>{/if}
            {#if item.preview}
              {const c = $derived(item.preview.counts)}
              <div class="counts">
                <div><b class="num">{count(c.accepted)}</b><span><Outcome outcome="accepted" /></span></div>
                <div><b class="num">{count(c.needs_review)}</b><span><Outcome outcome="needs_review" /></span></div>
                <div><b class="num">{count(c.rejected)}</b><span><Outcome outcome="rejected" /></span></div>
                <div><b class="num">{count(c.duplicate)}</b><span><Outcome outcome="duplicate" /></span></div>
              </div>
              {#each item.preview.warnings as w}<p class="flag">
                  <Icon name="gap" size={16} w={2} /><span>{w.message}</span>
                </p>{/each}
              {#if bankish}
                <div class="grid">
                  <label class="field">
                    Account
                    <select value={accountChoice} onchange={(e) => account(e.currentTarget.value)}>
                      <option value="">Work it out from the file</option>
                      {#each accounts as a (a.id)}<option value={String(a.id)}>{a.name}</option>{/each}
                      <option value="new">A new account</option>
                    </select>
                  </label>
                  {#if newAccount}<label class="field">
                      Name of the new account
                      <input
                        autocomplete="off"
                        value={item.options.account_name ?? ''}
                        placeholder="Checking 4417"
                        onchange={(e) => set('account_name', e.currentTarget.value.trim() || null)}
                      />
                    </label>{/if}
                </div>
              {:else if processorish}
                <label class="field narrow">
                  Card processor these sales went through
                  <input
                    autocomplete="off"
                    value={item.options.account_name ?? ''}
                    placeholder="Card processor"
                    list="processors"
                    onchange={(e) => (set('account_name', e.currentTarget.value.trim() || null), void preview(item))}
                  />
                  <datalist id="processors">
                    {#each app.detail?.processors ?? [] as p (p.id)}<option value={p.name}></option>{/each}
                  </datalist>
                </label>
              {/if}
              {#if item.kind === 'card_csv' || bankish}
                <label class="choice">
                  <input
                    type="checkbox"
                    checked={item.options.negate_amounts ?? false}
                    onchange={(e) => (set('negate_amounts', e.currentTarget.checked), void preview(item))}
                  />
                  <span>Positive amounts in this file are money out</span>
                </label>
              {/if}
              {#if problems.length}
                <h3>Rows that will not be imported as they are</h3>
                <ul class="rows">
                  {#each problems.slice(0, 50) as r (r.row_number)}<li>
                      <span class="rn num">{pdf ? r.raw[0] : `Row ${count(r.row_number)}`}</span>
                      <span class="orig">
                        {clip((pdf ? r.raw.slice(1) : r.raw.filter(Boolean)).join(', '), 150)}
                      </span>
                      <span class="rs">{r.reasons.map((x) => x.message).join(' ')}</span>
                      <Outcome outcome={r.outcome} />
                    </li>{/each}
                </ul>
                {#if c.total - c.accepted > 50}<p class="dim">
                    Showing the first 50 of {count(c.total - c.accepted)}. All are listed after import.
                  </p>{/if}
              {/if}
              {#if samples.length && !pdf}
                <h3>How the first rows are read</h3>
                <ul class="rows ok">
                  {#each samples as r (r.row_number)}<li>
                      <span class="rn num">Row {count(r.row_number)}</span>
                      <span class="vals">
                        {#each insp.mapping.flatMap((m) => r.normalized.filter((v) => v.field === m.field)) as v}<span>
                            <small>{insp.mapping.find((m) => m.field === v.field)?.label ?? v.field}</small>{clip(
                              v.value,
                              60,
                            )}
                          </span>{/each}
                      </span>
                    </li>{/each}
                </ul>
              {/if}
              {#if !pdf}
                <label class="field narrow">
                  Save this layout as a template (optional)
                  <input
                    autocomplete="off"
                    bind:value={item.templateName}
                    placeholder="Name, such as Harborline batch report"
                    maxlength="100"
                  />
                </label>
              {/if}
            {/if}
          {:else}
            <p class="line">Checked before importing.</p>
          {/if}
        </section>
      {/if}

      <!-- 4. Done -->
      {#if item.step === 4 && item.summary}
        {const c = $derived(item.summary.counts)}
        <section class="moment" data-step="4">
          <header>
            <span class="n">4</span>
            <h2>{item.undone ? 'Undone' : 'Imported'}</h2>
          </header>
          {#if item.undone}
            <p class="line">This import was removed. The file can be imported again.</p>
          {:else}
            <div class="counts">
              <div><b class="num">{count(c.accepted)}</b><span><Outcome outcome="accepted" /></span></div>
              <div><b class="num">{count(c.needs_review)}</b><span><Outcome outcome="needs_review" /></span></div>
              <div><b class="num">{count(c.rejected)}</b><span><Outcome outcome="rejected" /></span></div>
              <div><b class="num">{count(c.duplicate)}</b><span><Outcome outcome="duplicate" /></span></div>
            </div>
            {const delta = $derived(changes(item.before, item.after))}
            {#if delta.length}
              <h3>What changed in your business</h3>
              <ul class="delta">
                {#each delta as d}<li>
                    <span>{d.label}</span><b class="num">{count(d.was)} → {count(d.now)}</b>
                  </li>{/each}
              </ul>
            {:else}<p class="dim">No new records. Everything in this file was already here or was not accepted.</p>{/if}
            <div class="links">
              {#each places[item.kind] ?? [] as [id, label]}<Button size="s" icon="open" onclick={() => visit(id)}>
                  {label}
                </Button>{/each}
              {#if pdf}<Button size="s" tone="dark" onclick={(e) => sheet(e, 'pdf')}>
                  Check values against the page
                </Button>
              {:else}<Button size="s" onclick={(e) => sheet(e, 'rows')}>Review rows</Button>{/if}
              <Button size="s" tone="quiet" onclick={(e) => sheet(e, 'undo')}>Undo this import</Button>
            </div>
          {/if}
        </section>
      {/if}
    {/if}
  </div>

  <footer>
    {#if item?.error && item.phase === 'ready'}<p class="err" role="alert">{item.error}</p>{/if}
    {#if item?.phase === 'importing'}
      {const p = $derived(item.progress)}
      <div class="prog" role="status">
        <span>{p?.message ?? 'Importing'}{p?.total ? `, ${count(p.current)} of ${count(p.total)}` : ''}</span>
        <i><u style:transform="scaleX({p?.total ? p.current / p.total : 0.08})"></u></i>
      </div>
    {/if}
    <span class="grow"></span>
    {#if showSummary || !item}
      <Button tone="dark" onclick={close}>Done</Button>
    {:else if item.phase === 'importing'}
      <Button onclick={() => cancel(item)}>Stop</Button>
    {:else if item.phase === 'failed' || item.phase === 'skipped'}
      {#if hasNext}<Button tone="dark" onclick={advance}>Next file</Button>
      {:else if queue.items.length > 1}<Button tone="dark" onclick={() => (summaryOpen = true)}>See the summary</Button>
      {:else}<Button tone="dark" onclick={close}>Close</Button>{/if}
    {:else if item.phase === 'done'}
      {#if hasNext}<Button tone="dark" onclick={advance}>Next file</Button>
      {:else if queue.items.length > 1}<Button tone="dark" onclick={() => (summaryOpen = true)}>See the summary</Button>
      {:else}<Button tone="dark" onclick={close}>Done</Button>{/if}
    {:else if item.phase === 'ready' && insp}
      <Button tone="quiet" onclick={() => skip(item)}>Skip this file</Button>
      {#if item.step > 1}<Button onclick={() => go((item.step - 1) as Item['step'])}>Back</Button>{/if}
      {#if insp.duplicate_of}
        {#if hasNext}<Button tone="dark" onclick={() => skip(item)}>Next file</Button>{:else}<Button
            tone="dark"
            onclick={close}
          >
            Close
          </Button>{/if}
      {:else if item.step === 1}
        <Button tone="dark" onclick={() => go(2)}>{pdf ? 'See what was read' : 'Check the columns'}</Button>
      {:else if item.step === 2}
        <Button tone="dark" disabled={!!missing.length} onclick={() => go(3)}>
          {missing.length ? `Choose ${missing[0]!.label.toLowerCase()} first` : 'See what will happen'}
        </Button>
      {:else}
        {const c = $derived(item.preview?.counts)}
        {#if !item.preview && !item.previewing}<Button tone="dark" onclick={() => preview(item)}>Try again</Button>
        {:else}
          {const none = $derived(!pdf && !!c && !c.accepted && !c.needs_review)}
          <Button tone="dark" disabled={!c || item.previewing || none} onclick={() => commit(item)}>
            {#if pdf}Import this document
            {:else if none}Nothing to import
            {:else if c && !c.accepted}Keep {plural(c.needs_review, 'row')} for review
            {:else}Import {plural(c?.accepted ?? 0, 'row')}{/if}
          </Button>{/if}
      {/if}
    {/if}
  </footer>
</div>

<style>
  .imp {
    height: 100%;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr) auto;
    padding: 12px 14px 12px 12px;
    gap: 8px;
  }
  .imp.empty {
    height: auto;
    grid-template-rows: none;
  }
  .imp :global(.lead) {
    padding: 22px 84px 20px 30px;
  }
  h1 {
    font-size: var(--t-big);
    font-weight: 600;
    letter-spacing: -0.025em;
    line-height: 1.15;
    overflow-wrap: anywhere;
  }
  .imp :global(.lead > p) {
    color: var(--ink-2);
    margin-top: 4px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 14px;
    max-height: 76px;
    overflow: auto;
  }
  .chip {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 34px;
    padding: 0 14px 0 11px;
    border-radius: 99px;
    background: var(--pearl);
    color: var(--on-pearl);
    font-size: var(--t-label);
    white-space: nowrap;
  }
  .chip small {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .chip.on {
    background: linear-gradient(170deg, var(--graphite), var(--graphite-2));
    color: var(--on-graphite);
  }
  .chip.on small {
    color: var(--on-graphite-2);
  }
  .scroll {
    overflow-y: auto;
    padding: 4px 18px 8px;
    min-height: 0;
    scroll-padding-top: 4px;
  }
  .moment {
    padding: 18px 4px 22px;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 14px;
    border-bottom: 1px solid var(--line);
  }
  .moment:last-child {
    border-bottom: 0;
  }
  header {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  header h2 {
    flex: 1;
  }
  .n {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--well);
    font-weight: 600;
    font-size: var(--t-label);
  }
  h2 {
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.022em;
  }
  h3 {
    font-size: var(--t-lead);
    font-weight: 600;
    margin-top: 6px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
    gap: 12px;
    max-width: 900px;
  }
  .narrow {
    max-width: 420px;
  }
  .why {
    color: var(--ink-2);
    max-width: 70ch;
  }
  .line,
  .dim {
    color: var(--ink-2);
  }
  .flag {
    display: flex;
    gap: 10px;
    padding: 11px 14px;
    border-radius: var(--r-field);
    background: var(--st-unsure-bg);
    color: var(--st-unsure);
    font-size: var(--t-label);
    line-height: 1.45;
  }
  .flag span {
    overflow-wrap: anywhere;
  }
  .flag :global(svg) {
    flex: none;
    margin-top: 1px;
  }
  .bad p {
    max-width: 64ch;
  }
  .wait {
    padding: 30px 4px;
    color: var(--ink-2);
  }
  .ask {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 16px 18px;
    border-radius: var(--r-card);
    background: var(--well);
  }
  .ask p {
    flex: 1 1 300px;
  }
  .link {
    text-decoration: underline;
    text-decoration-color: var(--ink-faint);
    text-underline-offset: 3px;
  }
  .map {
    display: grid;
    gap: 2px;
  }
  .mh,
  .mr {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 56px minmax(0, 1fr);
    gap: 10px;
    align-items: start;
  }
  .mh {
    color: var(--ink-3);
    font-size: var(--t-micro);
    padding-bottom: 2px;
  }
  .mr {
    padding: 10px 0;
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .src {
    display: grid;
    gap: 5px;
  }
  .eg {
    color: var(--ink-3);
    font-size: var(--t-micro);
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
  }
  .wire {
    position: relative;
    height: 40px;
  }
  .wire::before {
    content: '';
    position: absolute;
    left: 2px;
    right: 2px;
    top: 19px;
    border-top: 1.6px solid var(--ink);
  }
  .wire::after {
    content: '';
    position: absolute;
    right: 0;
    top: 16px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--ink);
  }
  .wire.maybe::before {
    border-top-style: dashed;
    border-color: var(--st-unsure);
  }
  .wire.maybe::after {
    background: var(--st-unsure);
  }
  .wire.none::before {
    border-top: 1.6px dotted var(--ink-faint);
  }
  .wire.none::after {
    background: none;
    box-shadow: inset 0 0 0 1.6px var(--ink-faint);
  }
  .dst {
    display: grid;
    gap: 1px;
  }
  .dst b {
    font-weight: 560;
  }
  .dst small {
    color: var(--ink-3);
    font-weight: 450;
    font-size: var(--t-micro);
  }
  .dst > span {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .dst em {
    font-style: normal;
    font-size: var(--t-micro);
    font-weight: 600;
  }
  .dst em.need {
    color: var(--st-late);
  }
  .alts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
    margin-top: 3px;
  }
  .alt {
    height: 26px;
    padding: 0 11px;
    border-radius: 99px;
    background: var(--well);
    color: var(--ink);
  }
  .counts {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 10px;
    max-width: 760px;
  }
  .counts > div {
    display: grid;
    justify-items: start;
    gap: 6px;
    padding: 14px 16px;
    border-radius: var(--r-card);
    background: var(--well);
  }
  .counts b {
    font-size: var(--t-big);
    font-weight: 600;
    letter-spacing: -0.035em;
    line-height: 1.1;
  }
  .rows li {
    display: grid;
    grid-template-columns: 92px minmax(0, 1.2fr) minmax(0, 1fr) auto;
    gap: 14px;
    align-items: center;
    padding: 10px 2px;
    box-shadow: inset 0 -1px 0 var(--line);
    font-size: var(--t-label);
  }
  .rows.ok li {
    grid-template-columns: 92px minmax(0, 1fr);
  }
  .rn {
    color: var(--ink-3);
  }
  .orig,
  .rs {
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
  }
  .rs {
    color: var(--ink-2);
  }
  .vals {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 20px;
  }
  .vals span {
    display: grid;
  }
  .vals small {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .read {
    display: grid;
    grid-template-columns: minmax(130px, max-content) minmax(0, 1fr);
    gap: 6px 20px;
    margin: 0;
  }
  dt {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
    font-weight: 560;
  }
  .delta {
    max-width: 460px;
  }
  .delta li {
    display: flex;
    justify-content: space-between;
    padding: 8px 2px;
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .links {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .sum button {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 16px;
    width: 100%;
    padding: 14px 4px;
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .sum b {
    font-weight: 560;
    overflow-wrap: anywhere;
  }
  .sum span {
    color: var(--ink-2);
    font-size: var(--t-label);
  }
  footer {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 18px 4px;
    min-height: 50px;
  }
  .grow {
    flex: 1;
  }
  .err {
    color: var(--st-late);
    font-size: var(--t-label);
    max-width: 60ch;
  }
  .prog {
    display: grid;
    gap: 6px;
    font-size: var(--t-label);
    width: min(320px, 50%);
  }
  .prog i {
    height: 5px;
    border-radius: 9px;
    background: var(--well);
    overflow: hidden;
  }
  .prog u {
    display: block;
    height: 100%;
    background: var(--bar-on);
    transform-origin: left;
    transition: transform var(--d-move) var(--drawer);
  }
  @media (max-width: 760px) {
    .counts {
      grid-template-columns: repeat(2, 1fr);
    }
  }
</style>
