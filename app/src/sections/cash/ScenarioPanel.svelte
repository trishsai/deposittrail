<script lang="ts">
  // What if: four kinds of change, each moving the path while it is dragged and each showing its effect.
  import { call } from '../../lib/api/client';
  import type { Adjustment, BillSummary, Category, CustomerSummary, Scenario, Money } from '../../lib/api/types';
  import { addDays, amountFault, dateFault, day, money, parseAmount } from '../../lib/format';
  import { app, changed } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Icon from '../../lib/ui/Icon.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import Why from '../../lib/ui/Why.svelte';
  import { reset, run, set, subject, what } from './scenario.svelte';

  let { asOf }: { asOf: string } = $props();
  const business_id = app.business!.id,
    currency = app.business!.currency;
  const customers = query('customers_list', () => ({ business_id }));
  const categories = query('categories_list', () => ({ business_id }));
  const bills = query('bills_list', () => ({ business_id, page: { limit: 200 } }));
  const saved = query('cash_scenarios_list', () => ({ business_id }));

  const owing = $derived((customers.data?.rows ?? []).filter((c: CustomerSummary) => c.open_count > 0));
  const spendable = $derived((categories.data ?? []).filter((c: Category) => c.kind === 'expense'));
  const unpaid = $derived(
    (bills.data?.rows ?? []).filter((b: BillSummary) =>
      ['received', 'approved', 'scheduled', 'partial'].includes(b.status),
    ),
  );

  let kind = $state('late');
  let customer = $state(0),
    category = $state(0),
    bill = $state(0);
  let flow = $state('out'),
    oneName = $state(''),
    oneDate = $state(''),
    oneText = $state('');
  const customerId = $derived(customer || owing[0]?.ref.id || 0);
  const categoryId = $derived(category || spendable[0]?.id || 0);
  const picked = $derived(unpaid.find((b) => b.ref.id === bill) ?? unpaid[0]);

  const current = <K extends Adjustment['kind']>(k: K, id: number) =>
    what.changes.find((c): c is Extract<Adjustment, { kind: K }> => c.kind === k && subject(c) === `${k}:${id}`);
  const days = $derived(current('delay_customer', customerId)?.days ?? 0);
  const rate = $derived((current('change_category_cost', categoryId)?.rate_ppm ?? 0) / 10_000);
  const moved = $derived(current('move_bill', picked?.ref.id ?? 0));
  const shift = $derived(
    moved && picked?.due_on ? Math.round((Date.parse(moved.date) - Date.parse(picked.due_on)) / 864e5) : 0,
  );

  const oneMinor = $derived(parseAmount(oneText, currency));
  const badAmount = $derived(amountFault(oneText, currency)),
    badDate = $derived(dateFault(oneDate, asOf));
  const oneKey = $derived(`one:${oneName.trim() || 'One-off'}:${oneDate || addDays(asOf, 7)}`);
  function oneOff(minor: number | null) {
    const label = oneName.trim() || 'One-off',
      date = oneDate || addDays(asOf, 7);
    set(
      oneKey,
      minor ? { kind: 'add_one_off', label, date, amount: { minor: flow === 'out' ? -minor : minor, currency } } : null,
    );
  }

  // The wording carries the direction, so the figure is shown without its sign.
  const abs = (m: Money) => ({ ...m, minor: Math.abs(m.minor) });
  async function save() {
    // Saving under an existing name replaces that what-if.
    const same = saved.data?.find((s) => s.name.toLowerCase() === what.name.trim().toLowerCase());
    try {
      const r = await call('cash_scenario_save', {
        business_id,
        id: same?.id ?? what.id,
        name: what.name.trim(),
        adjustments: $state.snapshot(what.changes) as Adjustment[],
      });
      what.id = r.id;
      changed();
      say(same ? `Updated ${r.name}.` : `Saved as ${r.name}.`);
    } catch (e) {
      problem(e);
    }
  }
  async function drop(s: Scenario) {
    try {
      await call('cash_scenario_delete', { business_id, id: s.id });
      if (what.id === s.id) what.id = null;
      changed();
      say(`Deleted ${s.name}.`, {
        undo: async () => {
          await call('cash_scenario_save', { business_id, name: s.name, adjustments: s.adjustments }).catch(problem);
          changed();
        },
      });
    } catch (e) {
      problem(e);
    }
  }
  function load(s: Scenario) {
    what.id = s.id;
    what.name = s.name;
    what.changes = structuredClone($state.snapshot(s.adjustments) as Adjustment[]);
    void run();
  }
</script>

<Panel class="whatif" r={36} fill="var(--well)" edge="none">
  <div class="h">
    <h2>What if</h2>
    <Button size="s" tone="quiet" disabled={!what.changes.length} onclick={reset}>Reset</Button>
  </div>
  <Segmented
    size="s"
    label="Kind of change"
    options={[
      { id: 'late', label: 'Paid later' },
      { id: 'cost', label: 'Cost rises' },
      { id: 'one', label: 'One-off' },
      { id: 'move', label: 'Move bill' },
    ]}
    bind:value={kind}
  />
  <div class="ctl">
    {#if kind === 'late'}
      {#if owing.length}
        <select
          class="field"
          aria-label="Customer"
          value={customerId}
          onchange={(e) => (customer = +e.currentTarget.value)}
        >
          {#each owing as c (c.ref.id)}<option value={c.ref.id}>{c.name}</option>{/each}
        </select>
        <label class="lbl">
          {days ? `Pays ${days} days later` : 'Pays as expected'}
          <input
            class="slide"
            type="range"
            min="0"
            max="60"
            value={days}
            oninput={(e) => {
              const d = +e.currentTarget.value;
              set(
                `delay_customer:${customerId}`,
                d ? { kind: 'delay_customer', customer_id: customerId, days: d } : null,
              );
            }}
          />
        </label>
      {:else}<p class="dim">No customer owes anything, so there is nothing to delay.</p>{/if}
    {:else if kind === 'cost'}
      <select
        class="field"
        aria-label="Cost category"
        value={categoryId}
        onchange={(e) => (category = +e.currentTarget.value)}
      >
        {#each spendable as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
      </select>
      <label class="lbl">
        {rate ? `Costs ${rate > 0 ? 'up' : 'down'} ${Math.abs(rate)}%` : 'No change in cost'}
        <input
          class="slide"
          type="range"
          min="-30"
          max="60"
          value={rate}
          oninput={(e) => {
            const p = +e.currentTarget.value;
            set(
              `change_category_cost:${categoryId}`,
              p ? { kind: 'change_category_cost', category_id: categoryId, rate_ppm: p * 10_000 } : null,
            );
          }}
        />
      </label>
    {:else if kind === 'one'}
      <div class="two">
        <Segmented
          size="s"
          label="Money in or out"
          options={[
            { id: 'out', label: 'Out' },
            { id: 'in', label: 'In' },
          ]}
          bind:value={flow}
          onchange={() => oneMinor && oneOff(oneMinor)}
        />
        <input
          autocomplete="off"
          class="field"
          aria-label="Name of the one-off"
          placeholder="Name, e.g. oven repair"
          maxlength="60"
          bind:value={oneName}
        />
      </div>
      <form
        class="two"
        novalidate
        onsubmit={(e) => {
          e.preventDefault();
          if (!badDate) oneOff(oneMinor);
        }}
      >
        <input
          autocomplete="off"
          class="field num"
          inputmode="decimal"
          aria-label="Amount"
          placeholder="Amount"
          aria-invalid={!!badAmount}
          bind:value={oneText}
        />
        <input
          class="field"
          type="date"
          aria-label="Date"
          min={asOf}
          aria-invalid={!!badDate}
          value={oneDate || addDays(asOf, 7)}
          onchange={(e) => (oneDate = e.currentTarget.value)}
        />
        <Button size="s" type="submit" disabled={!oneMinor || !!badDate}>Add</Button>
      </form>
      <Why text={badAmount || badDate} />
    {:else if picked}
      <select class="field" aria-label="Bill" value={picked.ref.id} onchange={(e) => (bill = +e.currentTarget.value)}>
        {#each unpaid as b (b.ref.id)}<option value={b.ref.id}>
            {b.vendor_name}, {money(b.amount)}{b.due_on ? `, due ${day(b.due_on)}` : ''}
          </option>{/each}
      </select>
      {#if picked.due_on}
        <label class="lbl">
          {shift
            ? `Paid ${day(moved!.date)}, ${Math.abs(shift)} days ${shift > 0 ? 'later' : 'earlier'}`
            : `Paid when due, ${day(picked.due_on)}`}
          <input
            class="slide"
            type="range"
            min="-14"
            max="42"
            value={shift}
            oninput={(e) => {
              const n = +e.currentTarget.value;
              set(
                `move_bill:${picked.ref.id}`,
                n ? { kind: 'move_bill', bill_id: picked.ref.id, date: addDays(picked.due_on!, n) } : null,
              );
            }}
          />
        </label>
      {:else}<p class="dim">This bill has no due date, so it cannot be moved.</p>{/if}
    {:else}<p class="dim">No unpaid bills to move.</p>{/if}
  </div>

  {#if what.changes.length}
    <ul class="fx" aria-live="polite">
      {#each what.changes as c, i (subject(c))}{const d = $derived(what.result?.drivers[i])}
        <li>
          <div>
            <b>{d?.label ?? 'Working it out'}</b>
            <span>
              {!d
                ? ''
                : d.effect.minor
                  ? `${d.effect.minor < 0 ? 'Lowers' : 'Raises'} the low point by ${money(abs(d.effect))}`
                  : 'Low point unchanged'}
            </span>
          </div>
          <button class="rm press" aria-label="Remove {d?.label ?? 'change'}" onclick={() => set(subject(c), null)}>
            <Icon name="x" size={14} w={2} />
          </button>
        </li>{/each}
    </ul>
    <form
      class="two"
      onsubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <input
        autocomplete="off"
        class="field"
        aria-label="Scenario name"
        placeholder="Name this what-if"
        maxlength="100"
        bind:value={what.name}
      />
      <Button size="s" type="submit" disabled={!what.name.trim()}>Save</Button>
    </form>
  {:else}
    <p class="dim">Drag a control and the balance path moves. Nothing is saved or changed until you say so.</p>
  {/if}
  {#if saved.data?.length}
    <div class="chips" role="group" aria-label="Saved what-ifs">
      {#each saved.data as s (s.id)}<span class={['chip', what.id === s.id && 'on']}>
          <button class="press" aria-pressed={what.id === s.id} onclick={() => load(s)}>{s.name}</button>
          <button class="press rmc" aria-label="Delete {s.name}" onclick={() => drop(s)}>
            <Icon name="x" size={12} w={2} />
          </button>
        </span>{/each}
    </div>
  {/if}
</Panel>

<style>
  :global(.panel.whatif) {
    padding: 18px 18px 18px;
    display: grid;
    gap: 11px;
    align-content: start;
  }
  .h {
    display: flex;
    justify-content: space-between;
    align-items: center;
    height: 26px;
  }
  h2 {
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.026em;
  }
  .ctl {
    display: grid;
    gap: 8px;
    min-height: 84px;
    align-content: start;
  }
  .two {
    display: flex;
    gap: 6px;
    align-items: center;
    min-width: 0;
  }
  .two :global(.seg),
  .two :global(.btn) {
    flex: none;
  }
  .dim {
    color: var(--ink-3);
    font-size: var(--t-label);
    line-height: 1.35;
  }
  .fx {
    display: grid;
    gap: 4px;
  }
  .fx li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 6px 6px 14px;
    border-radius: 18px;
    background: var(--pearl);
    color: var(--on-pearl);
  }
  .fx div {
    flex: 1;
    min-width: 0;
    line-height: 1.25;
  }
  .fx b {
    display: block;
    font-size: var(--t-label);
    font-weight: 600;
  }
  .fx span {
    font-size: var(--t-micro);
    color: var(--ink-3);
  }
  .rm {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    flex: none;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    display: flex;
    align-items: center;
    border-radius: 99px;
    background: var(--pearl);
    color: var(--on-pearl);
    font-size: var(--t-micro);
  }
  .chip.on {
    background: var(--graphite);
    color: var(--on-graphite);
  }
  .chip button {
    min-height: 26px;
    padding: 0 2px 0 12px;
    border-radius: 99px;
  }
  .chip .rmc {
    display: grid;
    place-items: center;
    width: 26px;
    padding: 0;
    opacity: 0.6;
  }
  .chip .rmc:is(:hover, :focus-visible) {
    opacity: 1;
  }
</style>
