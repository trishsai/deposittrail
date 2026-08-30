<script lang="ts">
  // Can we pay this? An amount and a date, or one of the unpaid bills.
  import { call } from '../../lib/api/client';
  import type { BillSummary, CanPay } from '../../lib/api/types';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { addDays, amountFault, dateFault, day, money, parseAmount } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import Pill from '../../lib/ui/Pill.svelte';
  import Why from '../../lib/ui/Why.svelte';
  import CanPaySheet from './CanPaySheet.svelte';
  import { answers } from './answer';

  let { asOf }: { asOf: string } = $props();
  const business_id = app.business!.id,
    currency = app.business!.currency;
  const bills = query('bills_list', () => ({ business_id, page: { limit: 200 } }));
  const unpaid = $derived(
    (bills.data?.rows ?? []).filter((b: BillSummary) =>
      ['received', 'approved', 'scheduled', 'partial'].includes(b.status),
    ),
  );
  let bill = $state(0),
    text = $state(''),
    date = $state('');
  let answer = $state.raw<CanPay | null>(null),
    busy = $state(false);
  const chosen = $derived(unpaid.find((b) => b.ref.id === bill));
  const minor = $derived(parseAmount(text, currency));
  const when = $derived(date || addDays(asOf, 7));
  const badAmount = $derived(!chosen && amountFault(text, currency)),
    // The estimate runs for thirteen weeks.
    badDate = $derived(dateFault(when, asOf, addDays(asOf, 91)));
  // An answer only stands for the question that was asked.
  $effect(() => {
    void [bill, text, date, app.version];
    answer = null;
  });
  function choose(id: number) {
    bill = id;
    const b = unpaid.find((x) => x.ref.id === id);
    if (!b) return;
    // The amount is left to the engine, which knows what is still unpaid.
    text = '';
    if (b.due_on) date = b.due_on < asOf ? asOf : b.due_on;
  }
  async function ask(e: SubmitEvent) {
    e.preventDefault();
    if (badAmount || badDate) return;
    busy = true;
    try {
      answer = await call('cash_ask_can_pay', {
        business_id,
        date: when,
        ...(chosen ? { bill_id: chosen.ref.id } : { amount: { minor: minor!, currency } }),
      });
    } catch (err) {
      problem(err);
    } finally {
      busy = false;
    }
  }
</script>

<Panel class="canpay" r={36} fill="var(--well-2)" edge="none">
  <h2>Can we pay this?</h2>
  <form onsubmit={ask} novalidate>
    <select class="field" aria-label="Unpaid bill" value={bill} onchange={(e) => choose(+e.currentTarget.value)}>
      <option value={0}>Another amount</option>
      {#each unpaid as b (b.ref.id)}<option value={b.ref.id}>{b.vendor_name}, {money(b.amount)}</option>{/each}
    </select>
    <div class="two">
      {#if chosen}<span class="field fixed num">{money(chosen.amount)} bill</span>{:else}<input
          autocomplete="off"
          class="field num"
          inputmode="decimal"
          aria-label="Amount to pay"
          placeholder="Amount"
          aria-invalid={!!badAmount}
          bind:value={text}
        />{/if}
      <input
        class="field"
        type="date"
        aria-label="Pay on"
        min={asOf}
        max={addDays(asOf, 91)}
        aria-invalid={!!badDate}
        value={when}
        onchange={(e) => (date = e.currentTarget.value)}
      />
      <Button size="s" tone="dark" type="submit" {busy} disabled={!!badDate || (!chosen && !minor)}>Check</Button>
    </div>
    <Why text={badAmount || badDate} />
  </form>
  {#if answer}
    {const a = $derived(answers[answer.answer])}
    <div class="ans" role="status">
      <Pill tone={a.tone} icon={a.icon} label={a.label} />
      <p>
        {#if answer.lowest_after && answer.lowest_date}Lowest balance <b class="num">{money(answer.lowest_after)}</b> on
          {day(answer.lowest_date)}.{:else}{answer.text}{/if}
      </p>
      <Button size="s" onclick={(e) => openLayer(e.currentTarget, CanPaySheet, { answer }, 'Can we pay this?')}>
        See why
      </Button>
    </div>
  {/if}
</Panel>

<style>
  :global(.panel.canpay) {
    padding: 18px;
  }
  h2 {
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.025em;
    margin-bottom: 10px;
  }
  form {
    display: grid;
    gap: 6px;
  }
  .two {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.25fr) auto;
    gap: 6px;
  }
  .two :global(.btn) {
    height: 36px;
  }
  .fixed {
    display: flex;
    align-items: center;
    white-space: nowrap;
  }
  .ans {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: 10px;
    margin-top: 12px;
    font-size: var(--t-label);
    line-height: 1.3;
  }
</style>
