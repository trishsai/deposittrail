<script lang="ts">
  // The copies side by side. Fields that are the same are joined across them.
  import { call } from '../../lib/api/client';
  import type { BillDetail, DuplicateGroup } from '../../lib/api/types';
  import { openRef } from '../../lib/evidence/open';
  import { day, money, percent, plural } from '../../lib/format';
  import { app, changed } from '../../lib/state/app.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Pill from '../../lib/ui/Pill.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import DocPage from './DocPage.svelte';
  let { group }: { group: DuplicateGroup; close?: () => void } = $props();
  const business_id = app.business!.id;
  let bills = $state.raw<Record<number, BillDetail>>({});
  $effect(() => {
    void app.version;
    void Promise.all(
      group.members
        .filter((m) => m.ref.kind === 'vendor_bill')
        .map((m) => call('bill_get', { business_id, id: m.ref.id })),
    )
      .then((all) => (bills = Object.fromEntries(all.map((b) => [b.summary.ref.id, b]))))
      .catch(problem);
  });
  const cols = $derived(
    group.members.map((m) => {
      const b = m.ref.kind === 'vendor_bill' ? bills[m.ref.id] : undefined;
      const src = b?.sources[0] ?? m.sources[0];
      return {
        m,
        bill: b,
        pdf: b?.sources.find((x) => x.page != null),
        values: [
          m.counterparty ?? b?.summary.vendor_name ?? m.description,
          b ? (b.summary.number ?? 'None') : m.description,
          money(m.amount),
          b?.summary.issued_on ? day(b.summary.issued_on) : m.date ? day(m.date) : '',
          src ? `${src.file_name}, ${src.page != null ? `page ${src.page}` : `row ${src.row_number}`}` : 'Not recorded',
        ],
      };
    }),
  );
  // The owner keeps one bill; the others stay on file as copies of it and count in no total.
  const copyOf = (id: number) => bills[id]?.summary.duplicate_of?.id;
  const kept = $derived(group.members.map((m) => copyOf(m.ref.id)).find((id) => id != null));
  const paid = (id: number) => (bills[id]?.summary.paid.minor ?? 0) > 0;
  let busy = $state(false);
  async function keep(id: number | null, quiet = false) {
    busy = true;
    const ids = group.members.map((m) => m.ref.id);
    try {
      if (id == null) {
        for (const bill_id of ids.filter((x) => copyOf(x) != null))
          await call('bill_unmark_duplicate', { business_id, bill_id });
      } else {
        for (const bill_id of ids.filter((x) => x !== id))
          await call('bill_mark_duplicate', { business_id, bill_id, duplicate_of: id, note: null });
      }
      if (!quiet)
        say(
          id == null
            ? 'Every bill counts again.'
            : `Kept one bill. ${plural(ids.length - 1, 'copy', 'copies')} no longer counted.`,
          { undo: id == null ? undefined : () => keep(null, true) },
        );
    } catch (e) {
      problem(e);
    } finally {
      changed();
      busy = false;
    }
  }
  // Compared without spacing or punctuation, the way an invoice number is read.
  const bare = (s: string) => s.toLowerCase().replace(/[^a-z0-9]/g, '');
  const same = (row: number) =>
    cols.length > 1 && cols.every((c) => bare(c.values[row]!) === bare(cols[0]!.values[row]!));
  const labels = $derived(['Vendor', group.kind === 'bill' ? 'Number' : 'Line', 'Amount', 'Date', 'Came from']);
  const title = $derived(
    group.kind === 'double_payment'
      ? 'Paid more than was billed'
      : group.kind === 'card_charge'
        ? 'Two identical card charges'
        : `${plural(group.members.length, 'bill')} that look like one`,
  );
</script>

{#snippet decided()}
  <Button {busy} onclick={() => keep(null)}>They are different bills</Button>
  <Button
    tone="dark"
    onclick={(e) => openRef(e.currentTarget, group.members.find((m) => m.ref.id === kept)!.ref, 'The bill you kept')}
  >
    Open the one you kept
  </Button>
{/snippet}

<SheetFrame
  title={kept == null ? title : `One bill kept, ${plural(cols.length - 1, 'copy', 'copies')} set aside`}
  footer={kept == null ? undefined : decided}
  ready={Object.keys(bills).length > 0 || group.members.every((m) => m.ref.kind !== 'vendor_bill')}
  figure={kept == null ? money(group.exposure) : undefined}
  sub={kept != null
    ? 'You kept one of these. The others stay on file as copies and count in no total.'
    : `At risk of being paid twice. ${group.reasons.join(' ')} How sure: ${percent(group.confidence_ppm, 0)}, a ranking aid and not a certainty.`}
>
  <div class="well">
    <div class="grid" style:--n={cols.length}>
      <span></span>
      {#each cols as c, i (c.m.ref.kind + c.m.ref.id)}<button
          class="doc key"
          onclick={(e) => openRef(e.currentTarget, c.m.ref, c.m.description)}
        >
          {c.m.ref.kind === 'vendor_bill' ? `Bill ${i + 1}` : `Payment ${i}`}
        </button>{/each}
      {#each labels as label, row (label)}
        {const joined = $derived(same(row))}
        <span class="k">
          {label}{#if joined}<em>Same</em>{/if}
        </span>
        {#each cols as c (c.m.ref.kind + c.m.ref.id)}<span class={['v', joined && 'joined']}>
            {c.values[row]}
          </span>{/each}
      {/each}
      {#if group.kind === 'bill' && cols.length > 1}
        <span class="k">Your decision</span>
        {#each cols as c, i (c.m.ref.kind + c.m.ref.id)}<div class="call">
            {#if kept == null}<Button
                size="s"
                {busy}
                disabled={cols.some((o) => o !== c && paid(o.m.ref.id))}
                aria-label="Keep bill {i + 1}"
                onclick={() => keep(c.m.ref.id)}
              >
                Keep this one
              </Button>
            {:else if kept === c.m.ref.id}<Pill tone="ok" icon="check" label="Kept" />
            {:else}<Pill tone="wait" icon="copy" label="Copy, not counted" />{/if}
          </div>{/each}
      {/if}
    </div>
  </div>
  {#if cols.some((c) => c.pdf)}
    <div class="pages" style:--n={cols.length}>
      <span></span>
      {#each cols as c (c.m.ref.kind + c.m.ref.id)}<div>
          {#if c.pdf}<DocPage
              fileId={c.pdf.file_id}
              page={c.pdf.page!}
              fields={c.bill?.pdf_fields}
              name={c.pdf.file_name}
            />
          {:else}<p class="dim">A spreadsheet row, no page image.</p>{/if}
        </div>{/each}
    </div>
  {/if}
  <p class="dim tip">
    {#if group.kind !== 'bill'}Open a column to see the record behind it. If you paid twice, ask the vendor for a
      credit.
    {:else if kept != null}Approve the one you kept before you pay it, and tell the vendor about the copies.
    {:else if cols.filter((c) => paid(c.m.ref.id)).length > 1}More than one of these is already paid. Ask the vendor for
      a credit.
    {:else}Keep the one you will pay. Nothing is deleted, and you can undo it.{/if}
  </p>
</SheetFrame>

<style>
  .grid,
  .pages {
    display: grid;
    grid-template-columns: 96px repeat(var(--n), minmax(0, 1fr));
    column-gap: 0;
  }
  .pages {
    margin-top: 16px;
    padding: 0 15px;
    align-items: start;
  }
  .pages > div {
    margin: 0 5px;
    min-width: 0;
  }
  .tip {
    margin: 14px 15px 4px;
  }
  .doc {
    justify-self: stretch;
    margin: 0 5px 8px;
    height: 36px;
    border-radius: 99px;
    background: var(--pearl);
    color: var(--on-pearl);
    text-align: center;
    font-weight: 560;
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .k {
    display: grid;
    align-content: center;
    font-size: var(--t-label);
    color: var(--ink-3);
    padding: 7px 0;
  }
  em {
    font-style: normal;
    font-size: var(--t-micro);
    font-weight: 600;
    color: var(--st-unsure);
  }
  .v {
    display: flex;
    align-items: center;
    padding: 8px 12px;
    margin: 3px 5px;
    border-radius: 12px;
    box-shadow: inset 0 0 0 1px var(--line);
    font-size: var(--t-label);
    overflow-wrap: anywhere;
  }
  .call {
    display: flex;
    justify-content: center;
    align-items: center;
    min-height: 44px;
    padding-top: 6px;
  }
  .joined {
    margin: 3px 0;
    border-radius: 0;
    background: var(--st-unsure-bg);
    color: var(--st-unsure);
    font-weight: 600;
    box-shadow: none;
  }
  .k + .joined {
    border-radius: 12px 0 0 12px;
  }
  .joined:has(+ .k),
  .joined:last-child {
    border-radius: 0 12px 12px 0;
  }
</style>
