<script lang="ts">
  // What has been imported, whether it can be trusted, and what is still missing.
  import { untrack } from 'svelte';
  import { fade } from 'svelte/transition';
  import { isTauri } from '../../lib/api/client';
  import type { ImportBatch, TxnFilter } from '../../lib/api/types';
  import { surface } from '../../lib/evidence/open';
  import { choose, showImport, take } from '../../lib/files/intake.svelte';
  import { breakable, clip, kinds } from '../../lib/files/labels';
  import { current, fileSource, queue, unfinished } from '../../lib/files/queue.svelte';
  import Virtual from '../../lib/files/Virtual.svelte';
  import { count, day, plural } from '../../lib/format';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { stage } from '../../lib/stage/geometry.svelte';
  import { nav } from '../../lib/stage/navigate.svelte';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Icon from '../../lib/ui/Icon.svelte';
  import Orb from '../../lib/ui/Orb.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import SatinRow from '../../lib/ui/SatinRow.svelte';
  import Tray from './Tray.svelte';

  const args = () => (app.business ? { business_id: app.business.id } : null);
  const imports = query('import_list', args);
  const templates = query('template_list', args);
  const latest = query('transactions_list', () =>
    app.business ? { business_id: app.business.id, page: { limit: 1 } } : null,
  );

  const files = $derived(imports.data ?? []);
  const live = $derived(files.filter((b) => b.status === 'committed'));
  // Row counts, not money: these are tallies of what each import reported.
  const tally = $derived(
    live.reduce(
      (t, b) => ({
        accepted: t.accepted + b.counts.accepted,
        needs_review: t.needs_review + b.counts.needs_review,
        rejected: t.rejected + b.counts.rejected,
        duplicate: t.duplicate + b.counts.duplicate,
      }),
      { accepted: 0, needs_review: 0, rejected: 0, duplicate: 0 },
    ),
  );
  type Show = 'all' | 'accepted' | 'needs_review' | 'rejected' | 'duplicate';
  let show = $state<Show>('all');
  const listed = $derived(
    show === 'all'
      ? files.filter((b) => b.status !== 'preview')
      : live.filter((b) => b.counts[show as Exclude<Show, 'all'>] > 0),
  );
  const metrics = [
    { id: 'accepted', label: 'Accepted rows' },
    { id: 'needs_review', label: 'Need review' },
    { id: 'rejected', label: 'Rejected' },
    { id: 'duplicate', label: 'Already had' },
  ] as const;

  const waiting = $derived(unfinished());
  const headline = $derived(
    !imports.data
      ? 'Your records'
      : waiting
        ? `${plural(waiting, 'file')} waiting for you`
        : !live.length
          ? 'No records yet'
          : tally.needs_review
            ? `${plural(tally.needs_review, 'row')} ${tally.needs_review === 1 ? 'needs' : 'need'} your review`
            : tally.rejected
              ? `${plural(tally.rejected, 'row')} could not be read`
              : 'Your files are all read',
  );
  const asOf = $derived(app.business?.as_of_date ?? undefined);
  const lastImport = $derived(files.find((b) => b.committed_at)?.committed_at);
  const bankThrough = $derived(latest.data?.rows[0]?.date);

  const data = $derived(app.detail?.data);
  const gaps = $derived.by(() => {
    if (!data) return [];
    const all: [boolean, string, string][] = [
      [data.bank, 'A bank statement (CSV)', 'Available cash and deposits nobody can explain'],
      [data.sales, 'A sales export from Square or your till', 'Each sale followed to the bank'],
      [data.processor, 'Card processor exports or statements', 'What you really pay in card fees'],
      [data.invoices, 'Your customer invoice list', 'Who owes you and who is late'],
      [data.bills, 'Vendor bills', 'What is due and what looks billed twice'],
      [data.inventory, 'Product and inventory files', 'Supplier price rises and reorder cost'],
    ];
    return all.filter(([has]) => !has).map(([, what, unlocks]) => ({ what, unlocks }));
  });
  // The newest import of each kind of file, the longest ago first.
  const ages = $derived.by(() => {
    const newest = new Map<ImportBatch['source_kind'], string>();
    for (const b of live)
      if (b.committed_at && b.committed_at > (newest.get(b.source_kind) ?? ''))
        newest.set(b.source_kind, b.committed_at);
    return [...newest]
      .map(([kind, at]) => ({ kind, at }))
      .sort((a, b) => a.at.localeCompare(b.at))
      .slice(0, 6);
  });
  const review = $derived(live.filter((b) => b.counts.needs_review || b.counts.rejected).slice(0, 3));
  const bankRows = $derived(latest.data?.total_count);

  async function openFile(b: ImportBatch, from: HTMLElement) {
    try {
      const pdf = b.file_name.toLowerCase().endsWith('.pdf');
      if (pdf && b.status === 'committed')
        openLayer(
          from,
          (await import('../../lib/files/PdfSheet.svelte')).default,
          { file: b.file_id, name: b.file_name },
          b.file_name,
        );
      else
        openLayer(
          from,
          (await import('../../lib/files/ReviewSheet.svelte')).default,
          { batch: b.batch_id },
          b.file_name,
        );
    } catch (e) {
      problem(e);
    }
  }
  async function ledger(from: HTMLElement | null, filter?: TxnFilter) {
    try {
      openLayer(from, (await import('../../lib/files/LedgerSheet.svelte')).default, { filter }, 'All transactions');
    } catch (e) {
      problem(e);
    }
  }
  async function templateSheet(from: HTMLElement, template?: number) {
    try {
      openLayer(from, (await import('../../lib/files/TemplateSheet.svelte')).default, { template }, 'Import templates');
    } catch (e) {
      problem(e);
    }
  }

  // Development in a browser has no file dialog: the page's own picker, or a path on disk.
  let input: HTMLInputElement | undefined = $state(),
    path = $state('');
  function add(from: HTMLElement) {
    if (isTauri) void choose(from);
    else input?.click();
  }
  async function picked(el: HTMLInputElement) {
    const list = [...(el.files ?? [])];
    el.value = '';
    await take(await Promise.all(list.map(fileSource)), null).catch(problem);
  }
  function byPath() {
    const p = path.trim();
    if (!p) return;
    path = '';
    void take([{ kind: 'path', path: p }]);
  }

  // Links elsewhere in the app can land on the ledger.
  $effect(() => {
    const intent = nav.intent as { transactions?: boolean; filter?: TxnFilter } | null;
    if (intent?.transactions) untrack(() => void ledger(null, intent.filter));
  });
</script>

<input
  class="vh"
  type="file"
  multiple
  accept=".csv,.tsv,.txt,.pdf"
  bind:this={input}
  onchange={(e) => picked(e.currentTarget)}
  tabindex="-1"
  aria-hidden="true"
/>

<div class="focal" style:height="{stage.shelfY}px" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
  {#if stage.w && imports.data}<Tray
      files={live}
      width={stage.w}
      height={stage.shelfY}
      onopen={openFile}
      onadd={add}
    />{/if}
</div>

<div class="content" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
  <header class="top">
    <Button size="s" onclick={(e) => ledger(surface(e))}>All transactions</Button>
    <Button size="s" onclick={(e) => templateSheet(surface(e))}>Templates</Button>
  </header>
  <div class="say">
    <h1>{headline}</h1>
    <p>
      {bankThrough ? `Bank records through ${day(bankThrough, asOf)}.` : latest.data ? 'No bank records yet.' : ''}<br
      />
      {lastImport ? `Last import ${day(lastImport, asOf)}.` : imports.data ? 'Nothing imported yet.' : ''}
    </p>
  </div>

  <Panel class="ctl" r={30} fill="var(--glass)" edge="var(--glass-edge)">
    <div class="ctl-h"><b>Add records</b><span>CSV or PDF</span></div>
    <Button size="s" tone="dark" onclick={(e) => add(surface(e, '.panel'))}>Choose files</Button>
    {#if isTauri}<p class="hint">Or drop them anywhere in this window.</p>
    {:else}
      <form onsubmit={(e) => (e.preventDefault(), byPath())}>
        <input aria-label="Path of a file on this computer" placeholder="Or a file path" bind:value={path} />
        <Button size="s" type="submit" disabled={!path.trim()}>Add</Button>
      </form>
    {/if}
  </Panel>

  <div class="metrics" style:top="{stage.shelfY}px">
    {#each metrics as m (m.id)}
      <button class="metric" aria-pressed={show === m.id} onclick={() => (show = show === m.id ? 'all' : m.id)}>
        <span class="ml">{m.label}</span>
        <b class="num">{imports.data ? count(tally[m.id]) : ' '}</b>
      </button>
    {/each}
  </div>

  <div class="lower" style:left="{stage.nestW + 18}px" style:top="{stage.shelfY + 100}px">
    <Panel class="files" r={34}>
      <div class="fh">
        <h2>
          {show === 'all' ? 'Imported files' : `Files with ${metrics.find((m) => m.id === show)!.label.toLowerCase()}`}
        </h2>
        {#if show !== 'all'}<button class="all" onclick={() => (show = 'all')}>Show all</button>
        {:else}<span class="num">{imports.data ? plural(listed.length, 'file') : ''}</span>{/if}
      </div>
      <div class="vl">
        {#if imports.error}<p class="empty" role="alert">{imports.error.message}</p>
        {:else if imports.data && !listed.length}
          <p class="empty">
            {files.length
              ? 'No file has rows like that.'
              : 'Drop a bank statement here to start. Nothing leaves this computer.'}
          </p>
        {:else}
          <Virtual items={listed} height={56} label="Imported files" key={(b) => b.batch_id}>
            {#snippet row(b: ImportBatch, _i: number, on: boolean)}
              <button class="f" data-open tabindex={on ? 0 : -1} onclick={(e) => openFile(b, e.currentTarget)}>
                <span class="n">
                  <b title={b.file_name}>{breakable(clip(b.file_name, 34))}</b>
                  <small>{kinds[b.source_kind]}{b.committed_at ? `, ${day(b.committed_at, asOf)}` : ''}</small>
                </span>
                <span class="tags">
                  {#if b.status === 'undone'}<em class="wait"><Icon name="back" size={12} w={2.4} />Undone</em>
                  {:else if b.status === 'failed'}<em class="late"><Icon name="x" size={12} w={2.4} />Failed</em>
                  {:else}
                    <em><Icon name="check" size={12} w={2.4} />{count(b.counts.accepted)} in</em>
                    {#if b.counts.needs_review}<em class="unsure">
                        <Icon name="gap" size={12} w={2.4} />{count(b.counts.needs_review)} review
                      </em>{/if}
                    {#if b.counts.rejected}<em class="late">
                        <Icon name="x" size={12} w={2.4} />{count(b.counts.rejected)} rejected
                      </em>{/if}
                    {#if b.counts.duplicate}<em class="wait">
                        <Icon name="repeat" size={12} w={2.4} />{count(b.counts.duplicate)} repeat
                      </em>{/if}
                  {/if}
                </span>
              </button>
            {/snippet}
          </Virtual>
        {/if}
      </div>
    </Panel>
  </div>

  <div class="nest" style:width="{stage.nestW - 14}px" style:height="{stage.nestH - 14}px">
    <Panel class="tpls" shape="knob-tr" r={38} bite={72} ring={9} fill="var(--well)" edge="none">
      <h2>Templates</h2>
      {#if templates.data?.length}
        <p>A known layout is read the same way next time.</p>
        <ul>
          {#each templates.data.slice(0, stage.nestH > 220 ? 3 : 2) as t (t.id)}<li>
              <button onclick={(e) => templateSheet(surface(e, '.panel'), t.id)}>{breakable(clip(t.name, 30))}</button>
            </li>{/each}
        </ul>
      {:else}<p>Save a layout while importing, and the next file like it is recognised.</p>{/if}
    </Panel>
    <div class="kn">
      <Orb size={62} tone="dark" label="Open templates" onclick={(e: MouseEvent) => templateSheet(surface(e))} />
    </div>
  </div>
</div>

<div class="aside" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
  <Panel class="guide" r={42} ring={7} fill="var(--well)" edge="none">
    {#if waiting}
      {const c = $derived(current())}
      <h2>{c?.phase === 'importing' ? 'Importing' : 'Import in progress'}</h2>
      <p>
        {c ? breakable(clip(c.name, 40)) : ''}{queue.items.length > 1
          ? `, file ${queue.at + 1} of ${queue.items.length}`
          : ''}
      </p>
    {:else if live.length}
      <p class="fold"><b>Imports are previewed first,</b> nothing is saved until you agree, and each can be undone.</p>
    {:else}
      <h2>How an import goes</h2>
      <p>Nothing is saved until the third step.</p>
    {/if}
    {#if waiting || !live.length}<ol>
        {#each ['What this file is', 'How columns map', 'What will happen', 'Done, with undo'] as s, i}
          {const at = $derived(waiting ? (current()?.step ?? 1) : 0)}
          <li class={[at === i + 1 && 'now', at > i + 1 && 'past']} aria-current={at === i + 1 ? 'step' : undefined}>
            <span class="n">
              {#if at > i + 1}<Icon name="check" size={13} w={2.4} />{:else}{i + 1}{/if}
            </span>{s}
          </li>
        {/each}
      </ol>{/if}
    {#if waiting}<Button size="s" tone="dark" onclick={(e) => showImport(surface(e, '.panel'))}>Continue</Button>{/if}
  </Panel>

  {#if live.length}<Panel class="fresh" r={42} ring={7} fill="var(--well)" edge="none">
      <h2>How current</h2>
      <p>
        {bankThrough ? `Bank records reach ${day(bankThrough, asOf)}.` : 'No bank records yet.'} Oldest import first.
      </p>
      <ul>
        {#each ages as a (a.kind)}
          <li><span>{kinds[a.kind]}</span><b class="num">{day(a.at, asOf)}</b></li>
        {/each}
      </ul>
    </Panel>{/if}

  <Panel class="missing" r={42} ring={7} fill="var(--well-2)" edge="none">
    <h2>{!data ? 'What is here' : gaps.length ? 'Still missing' : 'Every kind is here'}</h2>
    {#if gaps.length}
      <ul>
        {#each gaps.slice(0, 3) as g}<li><b>{g.what}</b><span>Answers: {g.unlocks}.</span></li>{/each}
      </ul>
      {#if gaps.length > 3}<p>And {plural(gaps.length - 3, 'more kind')}.</p>{/if}
    {:else if data}
      <p>
        Bank, sales, processor, invoices, bills and stock have all been imported. Add newer exports to stay current.
      </p>
    {/if}
    {#if bankRows != null}
      <div class="ledger">
        <div><span>Bank ledger</span><b class="num">{count(bankRows)}</b></div>
        <Orb size={40} label="Open all transactions" onclick={(e: MouseEvent) => ledger(surface(e, '.panel'))} />
      </div>
    {/if}
  </Panel>

  <div class="next">
    <div class="nh">
      <h2>Rows that need you</h2>
      <span class="num">
        {review.length ? plural(live.filter((b) => b.counts.needs_review || b.counts.rejected).length, 'file') : ''}
      </span>
    </div>
    <div class="rows">
      {#each review as b (b.batch_id)}
        <SatinRow
          tone={b.counts.rejected ? 'gold' : 'mist'}
          icon={b.counts.rejected ? 'x' : 'gap'}
          title={clip(b.file_name, 30)}
          figures={[
            {
              label: b.counts.needs_review ? 'Review' : 'Rejected',
              value: count(b.counts.needs_review || b.counts.rejected),
            },
          ]}
          label="{b.file_name}: open the rows"
          onopen={(el) => openFile(b, el)}
        />
      {:else}<p class="clear">{imports.data ? 'Nothing is waiting on a decision.' : ''}</p>{/each}
    </div>
  </div>
</div>

<style>
  .top {
    position: absolute;
    left: 22px;
    right: 22px;
    top: 14px;
    display: flex;
    justify-content: space-between;
  }
  .top :global(.btn) {
    box-shadow: none;
  }
  .say {
    position: absolute;
    left: 32px;
    top: 82px;
    width: min(calc(100% - 340px), 430px);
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
  }
  .content :global(.ctl) {
    position: absolute;
    right: 22px;
    top: 80px;
    width: 264px;
    padding: 18px 18px;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 12px;
  }
  .content :global(.ctl .btn) {
    box-shadow: none;
  }
  .ctl-h {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
  }
  .ctl-h b {
    font-size: var(--t-lead);
    font-weight: 600;
    letter-spacing: -0.02em;
  }
  .ctl-h span,
  .hint {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  form {
    display: flex;
    gap: 6px;
  }
  form input {
    flex: 1;
    min-width: 0;
    height: 36px;
    border: 0;
    border-radius: 99px;
    padding: 0 14px;
    background: var(--pearl);
    color: var(--on-pearl);
    font-size: var(--t-label);
  }
  .metrics {
    position: absolute;
    left: 14px;
    right: 14px;
    height: 98px;
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    align-items: center;
  }
  .metric {
    position: relative;
    display: grid;
    align-content: center;
    gap: 2px;
    height: 74px;
    padding: 0 12px 0 20px;
    border-radius: 20px;
    min-width: 0;
  }
  .metric + .metric::before {
    content: '';
    position: absolute;
    left: 0;
    top: 8px;
    bottom: 8px;
    width: 1.5px;
    background: var(--rule);
  }
  .metric[aria-pressed='true'] {
    background: var(--pearl);
    color: var(--on-pearl);
  }
  .metric[aria-pressed='true'] .ml {
    color: inherit;
  }
  .ml {
    color: var(--ink-2);
    font-size: var(--t-body);
    line-height: 1.2;
  }
  .metric b {
    font-size: var(--t-figure);
    font-weight: 600;
    letter-spacing: -0.032em;
    line-height: 1.2;
  }
  .lower {
    position: absolute;
    right: 18px;
    bottom: 16px;
  }
  .lower :global(.files) {
    height: 100%;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    padding: 14px 10px 10px;
    container-type: inline-size;
  }
  .fh {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    padding: 0 12px 8px;
    gap: 10px;
  }
  .fh span,
  .all {
    color: var(--ink-3);
    font-size: var(--t-label);
    white-space: nowrap;
  }
  .all {
    color: var(--ink);
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  h2 {
    font-size: 1.125rem;
    font-weight: 600;
    letter-spacing: -0.025em;
    line-height: 1.25;
  }
  .vl {
    min-height: 0;
  }
  .empty {
    padding: 14px 12px;
    color: var(--ink-2);
    max-width: 44ch;
  }
  .f {
    width: 100%;
    height: 54px;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 10px;
    padding: 0 12px;
    border-radius: 18px;
    box-shadow: inset 0 -1px 0 var(--line);
    outline-offset: -2px;
  }
  @media (hover: hover) {
    .f:hover {
      background: var(--sheet-2);
    }
  }
  .n {
    display: grid;
    min-width: 0;
    line-height: 1.25;
  }
  .n b {
    font-weight: 560;
    font-size: var(--t-label);
    white-space: nowrap;
    overflow: hidden;
  }
  .n small {
    color: var(--ink-3);
    font-size: var(--t-micro);
    white-space: nowrap;
    overflow: hidden;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 4px;
  }
  em {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 22px;
    padding: 0 8px 0 6px;
    border-radius: 99px;
    font-style: normal;
    font-size: var(--t-micro);
    font-weight: 600;
    white-space: nowrap;
    color: var(--ink-2);
  }
  em.unsure {
    background: var(--st-unsure-bg);
    color: var(--st-unsure);
  }
  em.late {
    background: var(--st-late-bg);
    color: var(--st-late);
  }
  em.wait {
    background: var(--st-wait-bg);
    color: var(--st-wait);
  }
  .nest {
    position: absolute;
    left: 4px;
    bottom: 3px;
  }
  .nest :global(.tpls) {
    height: 100%;
    padding: 18px 20px;
    overflow: hidden;
  }
  .nest h2 {
    font-size: 1.25rem;
  }
  .nest p {
    font-size: var(--t-label);
    color: var(--ink-3);
    line-height: 1.32;
    margin-top: 4px;
    max-width: calc(100% - 50px);
  }
  .nest ul {
    margin-top: 10px;
  }
  .nest li button {
    width: 100%;
    padding: 6px 0;
    font-size: var(--t-label);
    font-weight: 560;
    box-shadow: inset 0 -1px 0 var(--line);
    line-height: 1.25;
  }
  .kn {
    position: absolute;
    right: 0;
    top: 0;
  }
  .aside {
    grid-auto-rows: max-content;
    align-content: start;
    overflow-y: auto;
    scrollbar-width: none;
  }
  .aside :global(.fresh) {
    padding: 18px 24px;
    display: grid;
    gap: 8px;
  }
  :global(.fresh) li {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    padding: 3px 0;
    font-size: var(--t-label);
    line-height: 1.3;
  }
  :global(.fresh) li b {
    font-weight: 600;
    white-space: nowrap;
  }
  .fold b {
    font-weight: 600;
    color: var(--ink);
  }
  .aside :global(.guide),
  .aside :global(.missing) {
    padding: 18px 24px;
    display: grid;
    gap: 8px;
    align-content: start;
  }
  .aside p {
    color: var(--ink-2);
    font-size: var(--t-label);
    overflow-wrap: anywhere;
  }
  ol {
    display: grid;
    gap: 2px;
  }
  ol li {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 32px;
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  ol li .n {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--pearl);
    color: var(--on-pearl);
    font-weight: 600;
  }
  ol .now {
    color: var(--ink);
    font-weight: 600;
  }
  ol .now .n {
    background: var(--graphite);
    color: var(--on-graphite);
  }
  :global(.missing) ul {
    display: grid;
    gap: 9px;
  }
  :global(.missing) li {
    display: grid;
    line-height: 1.3;
    font-size: var(--t-label);
  }
  :global(.missing) li span {
    color: var(--ink-3);
  }
  .ledger {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-top: 6px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
  }
  .ledger span {
    display: block;
    color: var(--ink-2);
    font-size: var(--t-label);
  }
  .ledger b {
    font-size: 1.5rem;
    font-weight: 600;
    letter-spacing: -0.034em;
  }
  .next {
    background: var(--ring);
    border-radius: 44px;
    margin: 0 -7px -4px;
    padding: 12px 7px 7px;
    min-height: 0;
    overflow: auto;
  }
  .nh {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    padding: 0 22px 8px;
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .nh h2 {
    color: var(--ink);
  }
  .rows {
    display: grid;
    gap: 5px;
    grid-auto-rows: 66px;
  }
  .clear {
    padding: 14px 22px;
  }
  @container room (max-width: 1090px) {
    .aside {
      grid-template: 'a b' auto 'd b' auto 'c b' auto / 1fr 1fr;
      padding: 0 10px 14px;
    }
    .aside :global(.guide) {
      grid-area: a;
    }
    .aside :global(.fresh) {
      grid-area: d;
    }
    .aside :global(.missing) {
      grid-area: b;
    }
    .next {
      grid-area: c;
    }
  }
  @container room (max-width: 860px) {
    h1 {
      font-size: 2.25rem;
    }
    .content :global(.ctl) {
      width: 236px;
    }
    .say {
      width: calc(100% - 300px);
    }
  }
</style>
