<script lang="ts">
  // One invoice: what is owed, when it is expected, its records, promises and reminders.
  import { call } from '../../lib/api/client';
  import type { RecordRef } from '../../lib/api/types';
  import Sources from '../../lib/evidence/Sources.svelte';
  import { openRef } from '../../lib/evidence/open';
  import { amountFault, dateFault, day, money, plural, parseAmount } from '../../lib/format';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { app, changed } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import Why from '../../lib/ui/Why.svelte';
  import PromiseList from './PromiseList.svelte';
  import ReminderSheet from './ReminderSheet.svelte';
  import DateField from '../../lib/ui/DateField.svelte';
  let { ref }: { ref: RecordRef; close?: () => void } = $props();
  const business_id = app.business!.id,
    currency = app.business!.currency;
  const asOf = app.business!.as_of_date ?? new Date().toISOString().slice(0, 10);
  const q = query('invoice_get', () => ({ business_id, id: ref.id }));
  const d = $derived(q.data);
  const s = $derived(d?.summary);

  let on = $state(''),
    text = $state(''),
    note = $state('');
  const badAmount = $derived(amountFault(text, currency)),
    badDate = $derived(s ? dateFault(on, s.issued_on, '', asOf) : '');
  async function record(e: SubmitEvent) {
    e.preventDefault();
    if (!on || badAmount || badDate) return;
    const minor = text.trim() ? parseAmount(text, currency) : null;
    try {
      const p = await call('promise_record', {
        business_id,
        invoice_id: ref.id,
        promised_on: on,
        amount: minor == null ? null : { minor, currency },
        note: note.trim() || null,
      });
      changed();
      on = text = note = '';
      say('Promise recorded.', {
        undo: async () => {
          await call('promise_update', { business_id, promise_id: p.ref.id, status: 'canceled' }).catch(problem);
          changed();
        },
      });
    } catch (err) {
      problem(err);
    }
  }
  const standing = $derived(
    !s
      ? ''
      : s.status === 'paid'
        ? 'Paid in full.'
        : s.days_overdue > 0
          ? `${plural(s.days_overdue, 'day')} overdue.`
          : s.due_on
            ? `Due ${day(s.due_on, asOf)}.`
            : 'No due date.',
  );
</script>

{#if d && s}
  <SheetFrame size="medium" title="{s.number}, {s.customer_name}" figure={money(s.open)} sub="Still open. {standing}">
    <section class="well">
      <table>
        <tbody>
          <tr><th scope="row">Issued</th><td class="r">{day(s.issued_on, asOf)}</td></tr>
          {#if s.due_on}<tr><th scope="row">Due</th><td class="r">{day(s.due_on, asOf)}</td></tr>{/if}
          <tr><th scope="row">Amount</th><td class="r num">{money(s.amount)}</td></tr>
          <tr><th scope="row">Paid</th><td class="r num">{money(s.paid)}</td></tr>
          {#if s.status !== 'paid' && d.expected_payment_date}<tr>
              <th scope="row">Expected (estimate)<br /><span class="dim">{d.expected_basis}</span></th>
              <td class="r">{day(d.expected_payment_date, asOf)}</td>
            </tr>{/if}
          {#if d.notes}<tr><th scope="row">Note</th><td class="r">{d.notes}</td></tr>{/if}
        </tbody>
      </table>
      {#if d.sources.length}<p class="dim">From <Sources sources={d.sources} max={3} /></p>{/if}
    </section>
    <section class="well">
      <h2>Payments matched to it</h2>
      {#if d.allocations.length}
        <table>
          <tbody>
            {#each d.allocations as a (a.ref.kind + a.ref.id)}<tr>
                <th scope="row">
                  <button class="link" onclick={(e) => openRef(e.currentTarget.closest('tr'), a.ref, a.description)}>
                    {a.description}
                  </button>
                </th>
                <td>{a.date ? day(a.date, asOf) : ''}</td>
                <td class="r num">{money(a.amount)}</td>
              </tr>{/each}
          </tbody>
        </table>
      {:else}<p class="none">No payment has been matched to this invoice.</p>{/if}
    </section>
    <section class="well">
      <h2>Promises</h2>
      {#if d.promises.length}<PromiseList promises={d.promises} />{/if}
      {#if s.open.minor > 0}
        <form onsubmit={record} novalidate>
          <label class="lbl">
            Promised by<DateField required hint="Date" min={s.issued_on} aria-invalid={!!badDate} bind:value={on} />
          </label>
          <label class="lbl">
            Amount, optional<input
              autocomplete="off"
              class="field num"
              inputmode="decimal"
              aria-invalid={!!badAmount}
              bind:value={text}
            />
          </label>
          <label class="lbl">
            Note<input autocomplete="off" class="field" maxlength="300" placeholder="Who said it" bind:value={note} />
          </label>
          <Button size="s" type="submit" disabled={!on || !!badAmount || !!badDate}>Record promise</Button>
        </form>
        <Why text={badDate || badAmount} />
      {/if}
      {#if d.reminders.length}<h2>Saved reminders</h2>
        <ul>
          {#each d.reminders as r (r.id)}<li>
              <button
                class="link"
                onclick={(e) =>
                  openLayer(e.currentTarget, ReminderSheet, { invoiceId: ref.id, draftId: r.id }, r.subject)}
              >
                {r.subject}
              </button>
            </li>{/each}
        </ul>{/if}
    </section>
    {#snippet footer()}
      <Button onclick={(e) => openRef(e.currentTarget, s.customer, s.customer_name)}>Open customer</Button>
      {#if s.open.minor > 0}<Button
          tone="dark"
          onclick={(e) => openLayer(e.currentTarget, ReminderSheet, { invoiceId: ref.id }, `Reminder for ${s.number}`)}
        >
          Draft reminder
        </Button>{/if}
    {/snippet}
  </SheetFrame>
{:else}
  <SheetFrame
    size="medium"
    ready={!!q.error}
    title={q.error ? 'This invoice could not be opened' : 'Invoice'}
    sub={q.error?.message ?? ''}
  />
{/if}

<style>
  form {
    display: grid;
    grid-template-columns: 150px 130px minmax(0, 1fr) auto;
    gap: 8px;
    align-items: end;
    margin: 10px 0 0;
  }
  form :global(.btn) {
    height: 36px;
  }
  .none {
    color: var(--ink-3);
    font-size: var(--t-label);
    margin: 0;
  }
  .link {
    text-align: left;
  }
</style>
