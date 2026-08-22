<script lang="ts">
  // One customer: balance, invoices, how they pay, promises and the effect of lateness.
  import type { RecordRef } from '../../lib/api/types';
  import { openDrill, openRef } from '../../lib/evidence/open';
  import { day, money, plural, words } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import Pill from '../../lib/ui/Pill.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import LateEffect from './LateEffect.svelte';
  import Lateness from './Lateness.svelte';
  import PromiseList from './PromiseList.svelte';
  let { ref }: { ref: RecordRef; close?: () => void } = $props();
  const business_id = app.business!.id;
  const asOf = app.business!.as_of_date ?? new Date().toISOString().slice(0, 10);
  const q = query('customer_get', () => ({ business_id, id: ref.id }));
  const d = $derived(q.data);
  let all = $state(false);
  const invoices = $derived(
    [...(d?.invoices ?? [])].sort(
      (a, b) => Number(b.open.minor > 0) - Number(a.open.minor > 0) || b.issued_on.localeCompare(a.issued_on),
    ),
  );
</script>

{#if d}
  <SheetFrame
    title={d.summary.name}
    figure={money(d.summary.open)}
    sub="Owed now{d.summary.overdue.minor > 0 ? `, of which ${money(d.summary.overdue)} is overdue` : ''}. {words(
      d.next_action,
    )}"
  >
    <section class="well">
      <h2>Invoices</h2>
      <table>
        <thead>
          <tr><th>Invoice</th><th>Due</th><th>State</th><th class="r">Amount</th><th class="r">Open</th></tr>
        </thead>
        <tbody>
          {#each all ? invoices : invoices.slice(0, 8) as i (i.ref.id)}<tr>
              <th scope="row">
                <button class="link" onclick={(e) => openRef(e.currentTarget.closest('tr'), i.ref, i.number)}>
                  {i.number}
                </button>
              </th>
              <td>{i.due_on ? day(i.due_on, asOf) : ''}</td>
              <td>
                {#if i.status === 'paid'}<Pill tone="ok" icon="check" label="Paid" />
                {:else if i.days_overdue > 0}<Pill
                    tone="late"
                    icon="clock"
                    label="{plural(i.days_overdue, 'day')} late"
                  />
                {:else if i.status === 'disputed'}<Pill tone="unsure" icon="gap" label="Disputed" />
                {:else if i.status === 'void'}<Pill tone="unsure" icon="x" label="Void" />
                {:else}<Pill tone="wait" icon="clock" label={i.status === 'partial' ? 'Part paid' : 'Not due'} />{/if}
              </td>
              <td class="r num">{money(i.amount)}</td>
              <td class="r num">{money(i.open)}</td>
            </tr>{/each}
        </tbody>
      </table>
      {#if invoices.length > 8}<Button size="s" onclick={() => (all = !all)}>
          {all ? 'Show fewer' : `Show all ${invoices.length}`}
        </Button>{/if}
    </section>
    {#if d.promises.length}<section class="well">
        <h2>Promises</h2>
        <PromiseList promises={d.promises} />
      </section>{/if}
    <section class="well">
      <h2>Payments received</h2>
      {#if d.payments.length}<table>
          <tbody>
            {#each d.payments.slice(0, 12) as p (p.ref.kind + p.ref.id)}<tr>
                <th scope="row">
                  <button class="link" onclick={(e) => openRef(e.currentTarget.closest('tr'), p.ref, p.description)}>
                    {p.description}
                  </button>
                </th>
                <td>{p.date ? day(p.date, asOf) : ''}</td>
                <td class="r num">{money(p.amount)}</td>
              </tr>{/each}
          </tbody>
        </table>{:else}<p class="dim">No payments from this customer are matched yet.</p>{/if}
    </section>
    {#snippet side()}
      <Panel class="s" r={32} fill="var(--well)" edge="none">
        <h2>How they pay</h2>
        <Lateness pattern={d.pattern} />
        <p class="dim">
          {d.pattern ? d.pattern.description : 'There are fewer than three paid invoices, so no habit is assumed.'}
        </p>
        {#if d.pattern}<p class="dim">Rests on {plural(d.pattern.sample_size, 'paid invoice')}.</p>{/if}
      </Panel>
      {#if d.summary.open.minor > 0}<Panel class="s" r={32} fill="var(--well-2)" edge="none">
          <h2>Effect on cash</h2>
          <LateEffect customerId={ref.id} name={d.summary.name} />
        </Panel>{/if}
    {/snippet}
    {#snippet footer()}
      <Button onclick={(e) => openDrill(e.currentTarget, d.summary.drill, d.summary.name)}>Open the records</Button>
    {/snippet}
  </SheetFrame>
{:else if q.error}<SheetFrame title="This customer could not be opened" sub={q.error.message}>
    <span></span>
  </SheetFrame>{/if}

<style>
  :global(.sf-side .s) {
    padding: 18px 22px;
  }
  :global(.sf-side .s .dim) {
    margin-top: 8px;
  }
</style>
