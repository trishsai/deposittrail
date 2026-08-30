<script lang="ts">
  // The copies side by side. Fields that are the same are joined across them.
  import { call } from '../../lib/api/client';
  import type { BillDetail, DuplicateGroup } from '../../lib/api/types';
  import { openRef } from '../../lib/evidence/open';
  import { day, money, percent, plural } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import { problem } from '../../lib/state/toast.svelte';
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

<SheetFrame
  {title}
  ready={Object.keys(bills).length > 0 || group.members.every((m) => m.ref.kind !== 'vendor_bill')}
  figure={money(group.exposure)}
  sub="At risk of being paid twice. {group.reasons.join(' ')} How sure: {percent(
    group.confidence_ppm,
    0,
  )}, a ranking aid and not a certainty."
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
  <p class="dim tip">Open a column to approve the one you will pay. Leave the others unapproved and tell the vendor.</p>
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
