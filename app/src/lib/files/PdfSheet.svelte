<script lang="ts">
  // The page beside what was read from it. Choosing a value moves the page to its place;
  // choosing a place on the page selects the value. Nothing counts as checked until the owner
  // says so.
  import { tick, untrack } from 'svelte';
  import { call, fileUrl } from '../api/client';
  import type { PdfField, PdfPage, Region } from '../api/types';
  import { day, money, plural } from '../format';
  import DateField from '../ui/DateField.svelte';
  import Why from '../ui/Why.svelte';
  import { app, changed } from '../state/app.svelte';
  import { problem, say } from '../state/toast.svelte';
  import { reduced } from '../design/motion';
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';
  import Panel from '../ui/Panel.svelte';
  import { breakable, sureness } from './labels';
  import { edges } from '../design/edges';

  let {
    file,
    name,
    page: startPage = 1,
    region,
  }: { file: number; name: string; page?: number; region?: Region | null } = $props();

  let fields = $state.raw<PdfField[] | null>(null),
    image = $state.raw<PdfPage | null>(null),
    pageNo = $state(untrack(() => startPage)),
    chosen = $state<number | null>(null),
    editing = $state(false),
    draft = $state(''),
    error = $state(''),
    busy = $state(false);
  let paper: HTMLElement | undefined = $state();

  const same = (a: Region, b: Region) => Math.abs(a.x - b.x) < 1 && Math.abs(a.y - b.y) < 1;
  /** A low-confidence or scanned reading is never drawn as if it were settled. */
  const doubtful = (f: PdfField) => f.status === 'unconfirmed' && (f.confidence_ppm < 850_000 || f.method === 'ocr');
  const statusWord = (f: PdfField) =>
    f.status === 'confirmed'
      ? 'Confirmed by you'
      : f.status === 'corrected'
        ? 'Corrected by you'
        : f.status === 'rejected'
          ? 'Marked wrong'
          : 'Not checked';
  const shown = (f: PdfField) =>
    f.money ? money(f.money) : f.date ? day(f.date, app.business?.as_of_date ?? undefined) : f.value;

  const field = $derived(fields?.find((f) => f.id === chosen) ?? null);
  const left = $derived(fields?.filter((f) => f.status === 'unconfirmed').length ?? 0);

  $effect(() => {
    const id = app.business?.id;
    if (!id) return;
    void call('pdf_fields', { business_id: id, file_id: file })
      .then((r) => {
        fields = r;
        untrack(() => {
          if (chosen != null) return;
          const hit = region ? r.find((f) => f.page === startPage && f.region && same(f.region, region)) : undefined;
          const first = hit ?? r.find((f) => f.status === 'unconfirmed') ?? r[0];
          if (first) void pick(first.id, true);
        });
      })
      .catch((e) => (error = e.message ?? String(e)));
  });
  $effect(() => {
    const id = app.business?.id,
      page = pageNo;
    if (!id) return;
    image = null;
    void call('pdf_page', { business_id: id, file_id: file, page })
      .then((r) => {
        if (page !== pageNo) return;
        image = r;
        void centre();
      })
      .catch((e) => (error = e.message ?? String(e)));
  });

  async function centre() {
    await tick();
    const el = paper?.querySelector<HTMLElement>('.box.on, .box.mark');
    el?.scrollIntoView({ block: 'center', inline: 'nearest', behavior: reduced() ? 'auto' : 'smooth' });
  }
  async function pick(id: number, focus = false) {
    chosen = id;
    editing = false;
    const f = fields?.find((x) => x.id === id);
    if (f && f.page !== pageNo) pageNo = f.page;
    await tick();
    const row = document.querySelector<HTMLElement>(`[data-field="${id}"]`);
    row?.scrollIntoView({ block: 'nearest' });
    if (focus) row?.focus({ preventScroll: true });
    void centre();
  }
  function step(by: number) {
    if (!fields?.length) return;
    const i = fields.findIndex((f) => f.id === chosen);
    const next = fields[Math.max(0, Math.min(fields.length - 1, i + by))];
    if (next) void pick(next.id, true);
  }
  // The engine checks the value too. These are the two slips worth catching while it is typed.
  const wrong = $derived.by(() => {
    if (!field || !/rate|fee/.test(field.field)) return '';
    if (/^\s*[-−(]/.test(draft)) return 'A rate or fee cannot be below zero.';
    return field.field.includes('percent') && parseFloat(draft) > 100 ? 'A percentage cannot be more than 100.' : '';
  });
  async function decide(change: { value?: string; reject?: boolean }) {
    const id = app.business?.id,
      f = field;
    if (!id || !f || busy) return;
    busy = true;
    try {
      const saved = await call('pdf_confirm_field', { business_id: id, field_id: f.id, ...change });
      fields = fields!.map((x) => (x.id === saved.id ? saved : x));
      editing = false;
      changed();
      say(
        change.reject
          ? `${saved.label} marked wrong. It is not used.`
          : `${saved.label} ${change.value != null ? 'corrected' : 'confirmed'}.`,
      );
      const next = fields.find((x) => x.status === 'unconfirmed');
      if (next) void pick(next.id, true);
      else await pick(saved.id, true);
    } catch (e) {
      problem(e);
    } finally {
      busy = false;
    }
  }
  async function edit() {
    if (!field) return;
    draft = field.date ?? field.value;
    editing = true;
    await tick();
    document.querySelector<HTMLInputElement>('.fix input')?.select();
  }
  function keys(e: KeyboardEvent) {
    if ((e.target as HTMLElement).closest('input') || e.metaKey || e.ctrlKey) return;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') step(e.key === 'ArrowDown' ? 1 : -1);
    else if (e.key === 'Enter' && (e.target as HTMLElement).hasAttribute('data-field')) void decide({});
    else if (e.key === 'e') void edit();
    else if (e.key === 'x') void decide({ reject: true });
    else return;
    e.preventDefault();
  }
  const place = (r: Region) => ({
    left: `${(r.x / image!.width) * 100}%`,
    top: `${(r.y / image!.height) * 100}%`,
    width: `${(r.width / image!.width) * 100}%`,
    height: `${(r.height / image!.height) * 100}%`,
  });
</script>

<div class="pdf">
  <div class="paper" bind:this={paper}>
    {#if image}
      <div class="page" style:aspect-ratio="{image.width} / {image.height}">
        <img src={fileUrl(image.image_path)} alt="Page {image.page} of {name}" />
        {#each fields?.filter((f) => f.page === pageNo && f.region) ?? [] as f (f.id)}
          {const p = $derived(place(f.region!))}
          <button
            class={['box', f.id === chosen && 'on', doubtful(f) && 'doubt', f.status]}
            style:left={p.left}
            style:top={p.top}
            style:width={p.width}
            style:height={p.height}
            tabindex="-1"
            aria-label="{f.label}: {shown(f)}"
            title={f.label}
            onclick={() => pick(f.id, true)}
          ></button>
        {/each}
        {#if region && pageNo === startPage && !fields?.some((f) => f.page === pageNo && f.region && same(f.region, region))}
          {const p = $derived(place(region))}
          <span class="box mark" style:left={p.left} style:top={p.top} style:width={p.width} style:height={p.height}
          ></span>
        {/if}
      </div>
    {:else if error}<p class="note" role="alert">{error}</p>
    {:else}<p class="note" role="status">Drawing the page.</p>{/if}
    {#if image && image.page_count > 1}
      <div class="pager">
        <Button size="s" disabled={pageNo <= 1} onclick={() => pageNo--}>Previous</Button>
        <span class="num">Page {pageNo} of {image.page_count}</span>
        <Button size="s" disabled={pageNo >= image.page_count} onclick={() => pageNo++}>Next page</Button>
      </div>
    {/if}
  </div>

  <div class="side">
    <Panel class="lead" r={32} fill="var(--satin)" edge="var(--ring-soft)">
      <h1>{breakable(name)}</h1>
      <p>
        {#if !fields}Reading the values.
        {:else if !fields.length}Nothing was read from this document.
        {:else if left}{plural(left, 'value')} of {fields.length} not checked yet.
        {:else}Every value has been checked.{/if}
        {#if image?.method === 'ocr'}
          This is a scan, so compare each value with the picture.{/if}
      </p>
    </Panel>
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div class="found" role="group" aria-label="Values read from this document" onkeydown={keys} {@attach edges}>
      {#each fields ?? [] as f (f.id)}
        <div class={['f', f.id === chosen && 'on']}>
          <button
            class={['pickf', f.id !== chosen && 'hov']}
            data-field={f.id}
            aria-current={f.id === chosen}
            tabindex={f.id === chosen ? 0 : -1}
            onclick={() => pick(f.id)}
          >
            <span class="l">{f.label}</span>
            <b class={['v num', f.status === 'rejected' && 'struck']}>{shown(f)}</b>
            <span class={['s', f.status, doubtful(f) && 'doubt']}>
              <Icon
                name={f.status === 'rejected' ? 'x' : f.status === 'unconfirmed' ? 'gap' : 'check'}
                size={13}
                w={2.2}
              />
              {statusWord(f)}{#if f.status === 'unconfirmed'}. {f.method === 'ocr' && f.confidence_ppm < 850_000
                  ? 'Hard to read on the scan'
                  : `Reading: ${sureness(f.confidence_ppm).toLowerCase()}`}{/if}
            </span>
          </button>
          {#if f.id === chosen}
            <div class="more">
              {#if f.raw_text !== f.value}<p>On the page: <q>{f.raw_text}</q></p>{/if}
              {#if f.affects}<p>Used for {f.affects}.</p>{/if}
              {#if editing}
                <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
                <form
                  class="fix"
                  onsubmit={(e) => (e.preventDefault(), void decide({ value: draft }))}
                  onkeydown={(e) => e.key === 'Escape' && (e.stopPropagation(), (editing = false))}
                >
                  {#if f.date}<DateField aria-label="Correct {f.label}" bind:value={draft} />{:else}<input
                      autocomplete="off"
                      class="field"
                      aria-label="Correct {f.label}"
                      maxlength="120"
                      aria-invalid={!!wrong}
                      bind:value={draft}
                    />{/if}
                  <div class="full"><Why text={wrong} /></div>
                  <Button size="s" tone="dark" type="submit" {busy} disabled={!draft.trim() || !!wrong}>Save</Button>
                  <Button size="s" onclick={() => (editing = false)}>Cancel</Button>
                </form>
              {:else}
                <div class="acts">
                  <Button size="s" tone="dark" {busy} onclick={() => decide({})}>Confirm</Button>
                  <Button size="s" onclick={edit}>Correct</Button>
                  <Button size="s" {busy} onclick={() => decide({ reject: true })}>Wrong</Button>
                </div>
              {/if}
            </div>
          {/if}
        </div>
      {/each}
    </div>
    <p class="keys">Up and down move. Enter confirms, E corrects, X marks wrong.</p>
  </div>
</div>

<style>
  .pdf {
    height: 100%;
    display: grid;
    grid-template-columns: minmax(0, 1fr) clamp(320px, 36%, 420px);
    gap: 12px;
    padding: 12px 14px 12px 12px;
  }
  .paper {
    position: relative;
    overflow: auto;
    border-radius: 36px;
    background: var(--well);
    padding: 24px;
    min-height: 0;
  }
  .page {
    position: relative;
    width: min(100%, 720px);
    margin: 0 auto;
    background: #fff;
    box-shadow: var(--sh-card);
    border-radius: 6px;
    overflow: hidden;
  }
  .page img {
    display: block;
    width: 100%;
    height: 100%;
  }
  .box {
    position: absolute;
    margin: -3px 0 0 -4px;
    box-sizing: content-box;
    padding: 3px 4px;
    border-radius: 7px;
    border: 1.5px solid rgba(65, 65, 66, 0.45);
    transition:
      background var(--d-quick) ease,
      box-shadow var(--d-quick) ease;
  }
  .box.doubt {
    border: 1.5px dashed #7d5a10;
  }
  .box.confirmed,
  .box.corrected {
    border-color: #2f6b4f;
  }
  .box.rejected {
    border-color: #9a3d22;
    border-style: dotted;
  }
  @media (hover: hover) and (pointer: fine) {
    .box:hover {
      background: rgba(47, 95, 208, 0.08);
      box-shadow: 0 0 0 3px rgba(47, 95, 208, 0.12);
    }
  }
  .box.on,
  .box.mark {
    border-width: 2.5px;
    border-color: #2f5fd0;
    background: rgba(47, 95, 208, 0.12);
    box-shadow: 0 0 0 4px rgba(47, 95, 208, 0.16);
  }
  .pager {
    position: sticky;
    bottom: 0;
    display: flex;
    justify-content: center;
    align-items: center;
    gap: 14px;
    margin-top: 16px;
    font-size: var(--t-label);
  }
  .note {
    padding: 30px;
    color: var(--ink-2);
  }
  .side {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr) auto;
    gap: 8px;
    min-height: 0;
  }
  .side :global(.lead) {
    padding: 22px 76px 20px 24px;
  }
  h1 {
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.025em;
    overflow-wrap: anywhere;
    line-height: 1.2;
  }
  .side :global(.lead p) {
    color: var(--ink-2);
    font-size: var(--t-label);
    margin-top: 5px;
  }
  .found {
    overflow: auto;
    display: grid;
    align-content: start;
    gap: 4px;
    padding: 2px;
  }
  .f {
    border-radius: var(--r-card);
  }
  .f.on {
    background: var(--well);
  }
  .pickf {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 1px;
    width: 100%;
    padding: 9px 16px;
    border-radius: var(--r-card);
    background: var(--hair);
    outline-offset: -2px;
  }
  .f.on .pickf {
    background: none;
  }
  .l {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .v {
    font-size: var(--t-lead);
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .struck {
    text-decoration: line-through;
  }
  .s {
    display: flex;
    gap: 5px;
    align-items: flex-start;
    font-size: var(--t-micro);
    color: var(--ink-2);
  }
  .s :global(svg) {
    margin-top: 2px;
  }
  .s.doubt,
  .s.doubt :global(svg) {
    color: var(--st-unsure);
  }
  .s.confirmed,
  .s.corrected {
    color: var(--st-ok);
  }
  .s.rejected {
    color: var(--st-late);
  }
  .more {
    display: grid;
    gap: 8px;
    padding: 0 16px 14px;
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  .more q {
    color: var(--ink);
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
  }
  .acts,
  .fix {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .fix input,
  .fix > :global(.date),
  .full {
    flex: 1 1 100%;
  }
  .keys {
    font-size: var(--t-micro);
    color: var(--ink-3);
    padding: 0 10px;
  }
</style>
