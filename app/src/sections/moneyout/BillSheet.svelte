<script lang="ts">
  // One bill: its lines, its source, what differs, and the approval. Approving never pays.
  import { call } from '../../lib/api/client';
  import type { RecordRef } from '../../lib/api/types';
  import Sources from '../../lib/evidence/Sources.svelte';
  import { openRef } from '../../lib/evidence/open';
  import { day, money, plural, quantity, unitPrice, words } from '../../lib/format';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { app, changed } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import Pill from '../../lib/ui/Pill.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import DocPage from './DocPage.svelte';
  import DuplicateSheet from './DuplicateSheet.svelte';
  import ThreeWaySheet from './ThreeWaySheet.svelte';
  import { billState, flagWords, unpaid } from './words';
  let { ref }: { ref: RecordRef; close?: () => void } = $props();
  const business_id = app.business!.id,
    currency = app.business!.currency;
  const asOf = app.business!.as_of_date ?? new Date().toISOString().slice(0, 10);
  const q = query('bill_get', () => ({ business_id, id: ref.id }));
  const d = $derived(q.data);
  const s = $derived(d?.summary);
  const cats = query('categories_list', () => ({ business_id }));
  const dups = query('bill_duplicates', () => ({ business_id }));
  const group = $derived(
    dups.data?.find((g) => g.members.some((m) => m.ref.kind === 'vendor_bill' && m.ref.id === ref.id)),
  );
  // A PDF source has a page to show beside the fields read from it.
  const pdf = $derived(d?.sources.find((x) => x.page != null));
  let busy = $state(false),
    rule = $state(false);

  async function decide(approve: boolean, quiet = false) {
    busy = true;
    try {
      await call(approve ? 'bill_approve' : 'bill_unapprove', { business_id, bill_id: ref.id });
      changed();
      if (!quiet)
        say(approve ? 'Bill approved. Nothing was paid.' : 'Approval withdrawn.', {
          undo: () => decide(!approve, true),
        });
    } catch (e) {
      problem(e);
    } finally {
      busy = false;
    }
  }
  async function notCopy() {
    busy = true;
    try {
      await call('bill_unmark_duplicate', { business_id, bill_id: ref.id });
      changed();
      say('This bill counts again.');
    } catch (e) {
      problem(e);
    } finally {
      busy = false;
    }
  }
  async function assign(category_id: number, create_rule: boolean, before: number | null) {
    try {
      const r = await call('category_assign', { business_id, refs: [ref], category_id, create_rule });
      changed();
      const name = cats.data?.find((c) => c.id === category_id)?.name;
      say(`Moved to ${name}.${r.rule_id ? ' Future bills from this vendor follow.' : ''}`, {
        undo:
          before == null
            ? undefined
            : async () => {
                if (r.rule_id) await call('category_rule_delete', { business_id, id: r.rule_id }).catch(problem);
                await call('category_assign', { business_id, refs: [ref], category_id: before }).catch(problem);
                changed();
              },
      });
    } catch (e) {
      problem(e);
    }
  }
  async function confirm(field_id: number) {
    try {
      await call('pdf_confirm_field', { business_id, field_id });
      changed();
      say('Field confirmed.');
    } catch (e) {
      problem(e);
    }
  }
</script>

{#if d && s}
  {const st = $derived(billState(s))}
  <SheetFrame
    size={pdf ? 'large' : 'medium'}
    title="{s.vendor_name}{s.number ? `, ${s.number}` : ''}"
    figure={money(s.amount)}
    sub="{s.due_on ? `Due ${day(s.due_on, asOf)}.` : 'No due date.'} {s.paid.minor
      ? `${money(s.paid)} paid.`
      : 'No bank payment seen.'}"
  >
    {#snippet lead()}
      <div class="tags">
        <Pill tone={st.tone} icon={st.icon} label={st.label} />
        {#each s.flags as f (f)}<Pill tone="unsure" icon="gap" label={flagWords[f]} />{/each}
      </div>
    {/snippet}
    <section class="well">
      <h2>{plural(d.lines.length, 'line')}</h2>
      <table>
        <thead>
          <tr>
            <th>Item</th><th class="r">Quantity</th><th class="r">Price</th><th class="r">Per base unit</th><th
              class="r"
            >
              Total
            </th>
          </tr>
        </thead>
        <tbody>
          {#each d.lines as l (l.line_no)}<tr>
              <th scope="row">
                {l.description}
                {#if l.pack_size_micro && l.pack_unit && l.pack_unit !== 'each'}<br /><span class="dim">
                    {quantity(l.pack_size_micro)}
                    {l.pack_unit} per {l.unit ?? 'pack'}
                  </span>{/if}
              </th>
              <td class="r num">
                {l.quantity_micro == null ? '' : quantity(l.quantity_micro)}
                {#if l.unit && l.unit !== 'each'}<span class="dim">{l.unit}</span>{/if}
              </td>
              <td class="r num">{l.unit_price_micro == null ? '' : unitPrice(l.unit_price_micro, currency)}</td>
              <td class="r num">
                {l.effective_unit_price_micro == null || l.kind !== 'item'
                  ? ''
                  : `${unitPrice(l.effective_unit_price_micro, currency)} ${l.pack_unit ?? ''}`}
              </td>
              <td class="r num">{money(l.total)}</td>
            </tr>{/each}
        </tbody>
      </table>
    </section>
    {#if d.prior}
      <section class="well">
        {const prior = $derived(d.prior)}
        <h2>Against the bill before</h2>
        <p>
          <button class="link" onclick={(e) => openRef(e.currentTarget, prior.ref, prior.number ?? 'Earlier bill')}>
            {prior.number ?? 'The earlier bill'}
          </button>
          of {day(prior.issued_on, asOf)} was {money(prior.amount)}. This one differs by
          <b class="num">{money(prior.difference, { sign: true })}</b>. {words(prior.changes.join(' '))}
        </p>
      </section>
    {/if}
    {#if d.payments.length}<section class="well">
        <h2>Payments</h2>
        <table>
          <tbody>
            {#each d.payments as p (p.ref.kind + p.ref.id)}<tr>
                <th scope="row">
                  <button class="link" onclick={(e) => openRef(e.currentTarget.closest('tr'), p.ref, p.description)}>
                    {p.description}
                  </button>
                </th>
                <td>{p.date ? day(p.date, asOf) : ''}</td>
                <td class="r num">{money(p.amount)}</td>
              </tr>{/each}
          </tbody>
        </table>
      </section>{/if}
    <section class="well">
      <div class="cat">
        <label class="lbl">
          Category
          <select
            class="field"
            value={s.category?.ref.id ?? 0}
            onchange={(e) => assign(+e.currentTarget.value, rule, s.category?.ref.id ?? null)}
          >
            <option value={0} disabled>No category</option>
            {#each cats.data?.filter((c) => c.kind === 'expense') ?? [] as c (c.id)}<option value={c.id}>
                {c.name}
              </option>{/each}
          </select>
        </label>
        <label class="choice">
          <input type="checkbox" bind:checked={rule} />Use this for future bills from {s.vendor_name}
        </label>
      </div>
      {#if d.sources.length}<p class="dim">Read from <Sources sources={d.sources} max={2} /></p>{/if}
    </section>
    {#snippet side()}
      {#if pdf}
        <DocPage fileId={pdf.file_id} page={pdf.page!} fields={d.pdf_fields} name={pdf.file_name} />
        {#if d.pdf_fields.some((f) => f.status === 'unconfirmed')}
          <Panel class="pad" r={26} fill="var(--well)" edge="none">
            <h2>Check what was read</h2>
            {#each d.pdf_fields.filter((f) => f.status === 'unconfirmed') as f (f.id)}<div class="fld">
                <span><small>{f.label}</small><b>{f.value}</b></span>
                <Button size="s" onclick={() => confirm(f.id)}>Confirm</Button>
              </div>{/each}
          </Panel>
        {/if}
      {:else}
        <Panel class="pad" r={32} fill="var(--well)" edge="none">
          <h2>Source</h2>
          <p class="dim">This bill came from a spreadsheet row, so there is no page image.</p>
          {#if d.sources.length}<p><Sources sources={d.sources} max={3} /></p>{/if}
        </Panel>
      {/if}
    {/snippet}
    {#snippet footer()}
      {#if group}<Button onclick={(e) => openLayer(e.currentTarget, DuplicateSheet, { group }, 'Compare copies')}>
          Compare copies
        </Button>{/if}
      {#if d.purchase_order && !s.duplicate_of}<Button
          onclick={(e) => openLayer(e.currentTarget, ThreeWaySheet, { billId: ref.id }, 'Order, delivery and bill')}
        >
          Order and delivery
        </Button>{/if}
      {#if s.duplicate_of}{const kept = $derived(s.duplicate_of)}
        <Button {busy} onclick={notCopy}>This is not a copy</Button>
        <Button tone="dark" onclick={(e) => openRef(e.currentTarget, kept, 'The bill you kept')}>
          Open the one you kept
        </Button>
      {:else if s.status === 'approved'}<Button {busy} onclick={() => decide(false)}>Withdraw approval</Button>
      {:else if unpaid(s) && s.status !== 'disputed'}<Button tone="dark" {busy} onclick={() => decide(true)}>
          Approve for payment
        </Button>{/if}
    {/snippet}
  </SheetFrame>
{:else}
  <SheetFrame
    size="medium"
    ready={!!q.error}
    title={q.error ? 'This bill could not be opened' : 'Bill'}
    sub={q.error?.message ?? ''}
  />
{/if}

<style>
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 14px;
  }
  p {
    margin: 0;
  }
  .cat {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 14px;
    margin: 0 0 6px;
  }
  .cat .lbl {
    width: 230px;
  }
  .fld {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    margin-bottom: 8px;
  }
  .fld span {
    display: grid;
    min-width: 0;
  }
  .fld small {
    color: var(--ink-3);
  }
</style>
