<script lang="ts">
  // Every assumption behind the estimate, where it came from, and a way to change it.
  import { call } from '../../lib/api/client';
  import type { Assumption } from '../../lib/api/types';
  import { openDrill } from '../../lib/evidence/open';
  import { addDays, amountFault, dateFault, money, parseAmount, words } from '../../lib/format';
  import { app, changed } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Pill from '../../lib/ui/Pill.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import Why from '../../lib/ui/Why.svelte';
  let _: { close?: () => void } = $props();
  const business_id = app.business!.id,
    currency = app.business!.currency;
  const q = query('cash_assumptions_list', () => ({ business_id }));
  const list = $derived(q.data ?? []);
  const groups = $derived(
    [
      { title: 'How late customers pay', rows: list.filter((a) => a.kind === 'payment_delay') },
      {
        title: 'Entered by you and other costs',
        rows: list.filter((a) => !['payment_delay', 'expected_inflow'].includes(a.kind)),
      },
      { title: 'Money expected in', rows: list.filter((a) => a.kind === 'expected_inflow') },
    ].filter((g) => g.rows.length),
  );

  const plain = (a: Assumption) => $state.snapshot(a) as Assumption;
  async function save(a: Assumption, done: string) {
    try {
      await call('cash_assumption_save', { business_id, assumption: a });
      changed();
      say(done);
    } catch (e) {
      problem(e);
    }
  }
  async function drop(a: Assumption) {
    const before = plain(a);
    try {
      await call('cash_assumption_delete', { business_id, id: a.id! });
      changed();
      say('Removed. History is used again where there is some.', {
        undo: () => save({ ...before, id: null }, 'Put back.'),
      });
    } catch (e) {
      problem(e);
    }
  }
  // A value that cannot be used goes back to what it was, and says so.
  const typed = (a: Assumption) => money(a.amount!).replace(/[^\d.,]/g, '');
  function setAmount(a: Assumption, input: HTMLInputElement) {
    const minor = parseAmount(input.value, currency);
    if (minor == null) {
      input.value = typed(a);
      return say('Not changed. Type an amount such as 450.00.', { tone: 'problem' });
    }
    const negative = (a.amount?.minor ?? 0) < 0;
    void save({ ...plain(a), amount: { minor: negative ? -minor : minor, currency } }, 'Assumption updated.');
  }

  function setDays(a: Assumption, input: HTMLInputElement) {
    const days = input.valueAsNumber;
    if (!Number.isInteger(days) || days < -60 || days > 365) {
      input.value = String(a.delay_days);
      return say('Not changed. Type whole days, from −60 to 365.', { tone: 'problem' });
    }
    void save({ ...plain(a), delay_days: days }, 'Assumption updated.');
  }

  let name = $state(''),
    amount = $state(''),
    date = $state(''),
    flow = $state('out'),
    cadence = $state('once');
  const asOf = app.business!.as_of_date ?? new Date().toISOString().slice(0, 10);
  const minor = $derived(parseAmount(amount, currency));
  const badAmount = $derived(amountFault(amount, currency)),
    badDate = $derived(dateFault(date, asOf));
  async function add(e: SubmitEvent) {
    e.preventDefault();
    await save(
      {
        kind: flow === 'in' ? 'expected_inflow' : cadence === 'once' ? 'one_off' : 'recurring_outflow',
        label: name.trim(),
        amount: { minor: flow === 'out' ? -minor! : minor!, currency },
        date: date || addDays(asOf, 7),
        cadence,
        certainty: 'estimate',
        provenance: 'owner',
        basis: '',
        enabled: true,
      },
      'Added to the estimate.',
    );
    name = amount = '';
  }
</script>

<SheetFrame
  ready={!!q.data || !!q.error}
  title="What the estimate assumes"
  sub="Change any of these and every balance in the calendar is worked out again. Bills and invoices you imported are counted as they are."
>
  <section class="well">
    <h2>Add something the records do not know about</h2>
    <form onsubmit={add} novalidate>
      <input
        autocomplete="off"
        class="field"
        aria-label="Name"
        placeholder="Name, e.g. quarterly insurance"
        maxlength="200"
        bind:value={name}
      />
      <input
        autocomplete="off"
        class="field num"
        inputmode="decimal"
        aria-label="Amount"
        placeholder="Amount"
        aria-invalid={!!badAmount}
        bind:value={amount}
      />
      <select class="field" aria-label="Money in or out" bind:value={flow}>
        <option value="out">Money out</option><option value="in">Money in</option>
      </select>
      <input
        class="field"
        type="date"
        aria-label="First date"
        min={asOf}
        aria-invalid={!!badDate}
        value={date || addDays(asOf, 7)}
        onchange={(e) => (date = e.currentTarget.value)}
      />
      <select class="field" aria-label="How often" bind:value={cadence}>
        <option value="once">Once</option><option value="weekly">Weekly</option><option value="biweekly">
          Every two weeks
        </option>
        <option value="monthly">Monthly</option><option value="quarterly">Quarterly</option><option value="annual">
          Yearly
        </option>
      </select>
      <Button size="s" tone="dark" type="submit" disabled={!name.trim() || !minor || !!badDate}>Add</Button>
    </form>
    <Why text={badAmount || badDate} />
  </section>
  {#if q.error}<p role="alert">{q.error.message}</p>{/if}
  {#each groups as g (g.title)}
    <section class="well">
      <h2>{g.title}</h2>
      <ul>
        {#each g.rows as a (a.id ?? a.label)}<li class={{ off: !a.enabled }}>
            <span class="t">
              <b>{a.label}</b>
              <small>{words(a.basis)}</small>
            </span>
            {#if a.provenance === 'owner'}<Pill tone="wait" icon="check" label="Yours" />{:else}<Pill
                tone="unsure"
                icon="gap"
                label="From history"
              />{/if}
            <span class="v">
              {#if a.kind === 'payment_delay'}
                <label class="days">
                  <input
                    autocomplete="off"
                    class="field num"
                    type="number"
                    min="-60"
                    max="365"
                    aria-label="{a.label}: days after the due date"
                    value={a.delay_days}
                    onchange={(e) => setDays(a, e.currentTarget)}
                  />days
                </label>
              {:else if a.amount}
                <input
                  autocomplete="off"
                  class="field num"
                  inputmode="decimal"
                  aria-label="{a.label}: amount"
                  value={typed(a)}
                  onchange={(e) => setAmount(a, e.currentTarget)}
                />
              {:else if a.rate_ppm != null}<span class="num">{a.rate_ppm / 10_000}%</span>{/if}
            </span>
            <label class="use">
              <input
                type="checkbox"
                checked={a.enabled}
                onchange={(e) =>
                  save(
                    { ...plain(a), enabled: e.currentTarget.checked },
                    e.currentTarget.checked ? 'Back in use.' : 'Left out of the estimate.',
                  )}
              />Use
            </label>
            <span class="x">
              {#if a.id != null}<Button size="s" onclick={() => drop(a)}>Remove</Button>{:else if a.drill}<Button
                  size="s"
                  tone="quiet"
                  onclick={(e) => openDrill(e.currentTarget, a.drill!, a.label)}
                >
                  Records
                </Button>{/if}
            </span>
          </li>{/each}
      </ul>
    </section>
  {/each}
</SheetFrame>

<style>
  form {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 1fr) 124px 150px 150px auto;
    gap: 6px;
    margin-bottom: 8px;
  }
  form :global(.btn) {
    height: 36px;
  }
  li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto 130px 56px 96px;
    align-items: center;
    gap: 12px;
    padding: 8px 0;
  }
  li + li {
    box-shadow: inset 0 1px 0 var(--line);
  }
  .off .t,
  .off .v {
    opacity: 0.6;
  }
  .t {
    display: grid;
    line-height: 1.3;
    min-width: 0;
  }
  .t b {
    font-weight: 560;
  }
  small {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .days,
  .use {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: var(--t-label);
  }
  .x {
    justify-self: end;
  }
  section.well {
    flex: none;
    margin-top: 10px;
  }
  .well:first-child {
    margin-top: 0;
  }
  @container sheet (max-width: 860px) {
    form {
      grid-template-columns: repeat(3, minmax(0, 1fr)) auto;
    }
    form > input[maxlength] {
      grid-column: span 2;
    }
    form > input[inputmode] {
      grid-column: span 2;
    }
  }
</style>
