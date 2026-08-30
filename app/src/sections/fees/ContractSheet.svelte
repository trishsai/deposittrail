<script lang="ts">
  // The agreed rates: typed in, or read from a contract PDF and confirmed against the page.
  import { call, fileUrl } from '../../lib/api/client';
  import type { Contract, ExpectedRate, FeeKind, PdfField, PdfPage, ProcessorFeeSummary } from '../../lib/api/types';
  import { money } from '../../lib/format';
  import { app, changed } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import { decimal, plain, shortName } from './words';
  import DateField from '../../lib/ui/DateField.svelte';

  let {
    processorId,
    processors,
    close,
  }: { processorId: number; processors: ProcessorFeeSummary[]; close: () => void } = $props();
  // svelte-ignore state_referenced_locally
  let pid = $state(String(processorId || processors[0]?.processor.id || 0));
  const business = $derived(app.business?.id);
  const name = $derived(processors.find((p) => String(p.processor.id) === pid)?.processor.name ?? 'Processor');
  const saved = query('fees_contract_get', () =>
    business && Number(pid) ? { business_id: business, processor_id: Number(pid) } : null,
  );
  const files = query('import_list', () => (business ? { business_id: business } : null));
  const pdfs = $derived((files.data ?? []).filter((f) => f.source_kind === 'pdf_contract' && !f.undone_at));

  let form = $state({ label: '', from: '', percent: '', fixed: '', monthly: '' });
  let filled = '',
    error = $state(''),
    busy = $state(false);
  const rate = (c: Contract | null, k: FeeKind) => c?.rates.find((r) => r.fee_kind === k && !r.channel);
  $effect(() => {
    const c = saved.data,
      key = pid + ':' + (c?.id ?? 'none');
    if (saved.loading || key === filled) return;
    filled = key;
    const p = rate(c, 'transaction_percent') ?? rate(c, 'transaction'),
      f = rate(c, 'transaction_fixed') ?? rate(c, 'transaction'),
      m = rate(c, 'monthly');
    form = {
      label: c?.label ?? `${name} rates`,
      from: c?.effective_from ?? '',
      percent: p?.rate_ppm != null ? plain(p.rate_ppm, 4) : '',
      fixed: f?.fixed ? plain(f.fixed.minor, 2) : '',
      monthly: m?.monthly ? plain(m.monthly.minor, 2) : '',
    };
    error = '';
  });

  const wrong = (text: string, places: number) => !!text.trim() && decimal(text, places) == null;
  const tooMuch = $derived((decimal(form.percent, 4) ?? 0) > 1_000_000);
  async function save(e: Event) {
    e.preventDefault();
    if (!business) return;
    const currency = app.business?.currency ?? 'USD';
    const rates: ExpectedRate[] = [];
    const ppm = form.percent.trim() ? decimal(form.percent, 4) : null,
      fixed = form.fixed.trim() ? decimal(form.fixed, 2) : null,
      monthly = form.monthly.trim() ? decimal(form.monthly, 2) : null;
    if (tooMuch) return (error = 'A percent of each sale cannot be more than 100.');
    if ((form.percent.trim() && ppm == null) || (form.fixed.trim() && fixed == null))
      return (error = 'Use plain numbers, such as 2.75 for percent and 0.10 for dollars.');
    if (form.monthly.trim() && monthly == null) return (error = 'Monthly fee needs to be a number, such as 10.00.');
    if (ppm != null) rates.push({ fee_kind: 'transaction_percent', rate_ppm: ppm });
    if (fixed != null) rates.push({ fee_kind: 'transaction_fixed', fixed: { minor: fixed, currency } });
    if (monthly != null) rates.push({ fee_kind: 'monthly', monthly: { minor: monthly, currency } });
    if (!rates.length) return (error = 'Enter at least one rate.');
    const before = saved.data;
    // Rates this form does not show are kept as they were.
    const shown: FeeKind[] = ['transaction_percent', 'transaction_fixed', 'transaction', 'monthly'];
    rates.push(...(before?.rates.filter((r) => r.channel || !shown.includes(r.fee_kind)) ?? []));
    busy = true;
    try {
      await call('fees_contract_set', {
        business_id: business,
        contract: {
          id: before?.id,
          processor_id: Number(pid),
          label: form.label.trim() || `${name} rates`,
          effective_from: form.from || null,
          effective_to: before?.effective_to,
          source_file_id: fileId ?? before?.source_file_id,
          rates,
        },
      });
      changed();
      say(`Saved agreed rates for ${name}.`, {
        undo: before
          ? async () => {
              await call('fees_contract_set', { business_id: business, contract: before }).catch(problem);
              changed();
            }
          : undefined,
      });
      close();
    } catch (err) {
      error = err instanceof Error ? err.message : String(err);
    } finally {
      busy = false;
    }
  }

  // The contract PDF: its page with each value boxed, awaiting the owner's confirmation.
  let fileId = $state<number | null>(null),
    fields = $state.raw<PdfField[]>([]),
    page = $state.raw<PdfPage | null>(null),
    pageNo = $state(1),
    at = $state<number | null>(null),
    fixing = $state<number | null>(null),
    fix = $state('');
  async function openPdf(id: number) {
    fileId = id;
    pageNo = 1;
    try {
      fields = await call('fees_contract_pdf_fields', { business_id: business!, file_id: id });
      await turn(1);
    } catch (e) {
      problem(e);
    }
  }
  async function turn(n: number) {
    pageNo = n;
    page = await call('pdf_page', { business_id: business!, file_id: fileId!, page: n });
  }
  async function decide(f: PdfField, o: { value?: string; reject?: boolean }) {
    try {
      const next = await call('pdf_confirm_field', { business_id: business!, field_id: f.id, ...o });
      fields = fields.map((x) => (x.id === f.id ? next : x));
      fixing = null;
      changed();
    } catch (e) {
      problem(e);
    }
  }
  const usable = $derived(fields.filter((f) => f.status === 'confirmed' || f.status === 'corrected'));
  function use() {
    const get = (k: string) => usable.find((f) => f.field === k)?.value;
    form.percent = get('rate_percent')?.replace('%', '') ?? form.percent;
    form.fixed = get('fixed_fee') ?? form.fixed;
    form.monthly = get('monthly_fee') ?? form.monthly;
    form.from = get('effective_date') ?? form.from;
    say('Filled in from the confirmed values. Check them, then save.');
  }
  const status: Record<PdfField['status'], string> = {
    unconfirmed: 'Awaiting your check',
    confirmed: 'Confirmed',
    corrected: 'Corrected',
    rejected: 'Marked wrong',
  };
</script>

<SheetFrame
  ready={!!saved.data || !saved.loading}
  title="Agreed rates for {name}"
  sub="Charges are compared with these. They are your contract, not market rates."
>
  {#snippet lead()}
    {#if processors.length > 1}<div class="who">
        <Segmented
          size="s"
          label="Processor"
          options={processors.map((p) => ({ id: String(p.processor.id), label: shortName(p.processor.name) }))}
          bind:value={pid}
        />
      </div>{/if}
  {/snippet}
  <div class={['cols', page && 'split']}>
    <div class="well">
      <form id="rates" onsubmit={save}>
        <label class="field wide">
          Name for these rates<input autocomplete="off" bind:value={form.label} maxlength="80" />
        </label>
        <label class="field">
          Percent of each sale<input
            autocomplete="off"
            bind:value={form.percent}
            inputmode="decimal"
            placeholder="2.75"
            aria-invalid={wrong(form.percent, 4) || tooMuch}
          />
        </label>
        <label class="field">
          Fixed fee per sale<input
            autocomplete="off"
            bind:value={form.fixed}
            inputmode="decimal"
            placeholder="0.10"
            aria-invalid={wrong(form.fixed, 2)}
          />
        </label>
        <label class="field">
          Monthly fee<input
            autocomplete="off"
            bind:value={form.monthly}
            inputmode="decimal"
            placeholder="10.00"
            aria-invalid={wrong(form.monthly, 2)}
          />
        </label>
        <label class="field">Starts on<DateField bind:value={form.from} /></label>
      </form>
      {#if error}<p class="problem" role="alert">{error}</p>{/if}

      <h2 class="gap">Read them from a contract PDF</h2>
      {#if pdfs.length}
        <div class="files">
          {#each pdfs as f (f.file_id)}
            <Button size="s" tone={fileId === f.file_id ? 'dark' : 'pearl'} onclick={() => openPdf(f.file_id)}>
              {f.file_name}
            </Button>
          {/each}
        </div>
      {:else}<p class="note">No contract PDF is imported. Import one in Records, or type the rates above.</p>{/if}

      {#if page}
        <ul>
          {#each fields as f (f.id)}
            <li class={[at === f.id && 'at']} onpointerenter={() => (at = f.id)} onpointerleave={() => (at = null)}>
              <div>
                <small>{f.label}, {status[f.status].toLowerCase()}</small>
                <b>{f.money ? money(f.money) : f.value}</b>
              </div>
              {#if fixing === f.id}
                <form
                  class="fix"
                  onsubmit={(e) => {
                    e.preventDefault();
                    void decide(f, { value: fix });
                  }}
                >
                  <label class="field">
                    <span class="vh">Correct value for {f.label}</span><input autocomplete="off" bind:value={fix} />
                  </label>
                  <Button size="s" tone="dark" type="submit">Save</Button>
                  <Button size="s" onclick={() => (fixing = null)}>Cancel</Button>
                </form>
              {:else}
                <div class="btns">
                  <Button size="s" disabled={f.status === 'confirmed'} onclick={() => decide(f, {})}>Confirm</Button>
                  <Button
                    size="s"
                    onclick={() => {
                      fixing = f.id;
                      fix = f.value;
                    }}
                  >
                    Correct
                  </Button>
                  <Button size="s" disabled={f.status === 'rejected'} onclick={() => decide(f, { reject: true })}>
                    Wrong
                  </Button>
                </div>
              {/if}
            </li>
          {/each}
        </ul>
        <Button size="s" disabled={!usable.length} onclick={use}>Fill the form from confirmed values</Button>
      {/if}
    </div>
    {#if page}
      <figure>
        <div class="sheet" style:aspect-ratio="{page.width} / {page.height}">
          <img src={fileUrl(page.image_path)} alt="Page {page.page} of the contract" />
          {#each fields.filter((f) => f.page === pageNo && f.region) as f (f.id)}
            <button
              class={['box', at === f.id && 'at', f.status]}
              aria-label="{f.label}: {f.raw_text}"
              title="{f.label}: {f.raw_text}"
              onpointerenter={() => (at = f.id)}
              onpointerleave={() => (at = null)}
              onfocus={() => (at = f.id)}
              style:left="{(f.region!.x / page.width) * 100}%"
              style:top="{(f.region!.y / page.height) * 100}%"
              style:width="{(f.region!.width / page.width) * 100}%"
              style:height="{(f.region!.height / page.height) * 100}%"
            ></button>
          {/each}
        </div>
        {#if page.page_count > 1}<figcaption>
            <Button size="s" disabled={pageNo <= 1} onclick={() => turn(pageNo - 1)}>Previous page</Button>
            <span class="num">{pageNo} of {page.page_count}</span>
            <Button size="s" disabled={pageNo >= page.page_count} onclick={() => turn(pageNo + 1)}>Next page</Button>
          </figcaption>{/if}
      </figure>
    {/if}
  </div>
  {#snippet footer()}
    <Button onclick={close}>Close without saving</Button>
    <Button tone="dark" type="submit" form="rates" {busy}>Save agreed rates</Button>
  {/snippet}
</SheetFrame>

<style>
  .who {
    margin-top: 14px;
  }
  .cols.split {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 0.9fr);
    gap: 24px;
    align-items: start;
  }
  #rates {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
    gap: 12px;
    max-width: 720px;
    margin-bottom: 8px;
  }
  .wide {
    grid-column: 1 / -1;
  }
  .gap {
    margin-top: 22px;
  }
  .files,
  .btns,
  .fix {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  ul {
    margin: 12px 0;
  }
  li {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    padding: 9px 10px;
    border-radius: 16px;
  }
  li + li {
    box-shadow: inset 0 1px 0 var(--line);
  }
  li.at {
    background: var(--pearl);
  }
  li small {
    display: block;
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  figure {
    position: sticky;
    top: 0;
  }
  .sheet {
    position: relative;
    background: #fff;
    border-radius: 12px;
    box-shadow: var(--sh-card);
    overflow: hidden;
  }
  img {
    display: block;
    width: 100%;
    height: 100%;
  }
  .box {
    position: absolute;
    border-radius: 4px;
    outline: 1.5px dashed #7d5a10;
    outline-offset: 2px;
  }
  .box.confirmed,
  .box.corrected {
    outline: 1.5px solid #2f6b4f;
  }
  .box.at {
    background: rgba(236, 200, 119, 0.3);
  }
  figcaption {
    display: flex;
    justify-content: center;
    align-items: center;
    gap: 12px;
    margin-top: 10px;
  }
</style>
