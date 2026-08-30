<script lang="ts">
  // The customer in focus: what they owe, how they pay, what they promised and what to do next.
  import { openRef } from '../../lib/evidence/open';
  import { day, money, plural, words } from '../../lib/format';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Orb from '../../lib/ui/Orb.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import Pill from '../../lib/ui/Pill.svelte';
  import LateEffect from './LateEffect.svelte';
  import Lateness from './Lateness.svelte';
  import ReminderSheet from './ReminderSheet.svelte';
  import { promiseLook } from './promise';

  let { id }: { id: number } = $props();
  const business_id = app.business!.id;
  const q = query('customer_get', () => ({ business_id, id }));
  const d = $derived(q.data);
  // The oldest invoice still owed is the one to chase.
  const next = $derived(
    d?.invoices
      .filter((i) => i.open.minor > 0 && i.status !== 'void' && i.status !== 'disputed')
      .sort((a, b) => (a.due_on ?? '9999').localeCompare(b.due_on ?? '9999'))[0],
  );
  const draft = (from: HTMLElement) =>
    next && openLayer(from, ReminderSheet, { invoiceId: next.ref.id }, `Reminder for ${next.number}`);
</script>

{#if d}
  <Panel class="cust" r={36} fill="var(--well)" edge="none">
    <div class="h">
      <h2>{d.summary.name}</h2>
      <Orb
        size={40}
        label="Open {d.summary.name}"
        onclick={(e: MouseEvent) =>
          openRef((e.currentTarget as HTMLElement).closest<HTMLElement>('.panel'), d.summary.ref, d.summary.name)}
      />
    </div>
    <div class="bal">
      <div><span>Owes</span><b class="num">{money(d.summary.open)}</b></div>
      <div>
        <span>Overdue</span><b class={['num', d.summary.overdue.minor > 0 && 'late']}>{money(d.summary.overdue)}</b>
      </div>
    </div>
    <Lateness pattern={d.pattern} />
    <p class="dim">
      {d.pattern
        ? `Based on ${plural(d.pattern.sample_size, 'paid invoice')}.`
        : 'A habit is shown after three paid invoices.'}
    </p>
    <p class="next">{words(d.next_action)}</p>
    {#if d.promises.length}
      <ul>
        {#each d.promises.slice(0, 2) as p (p.ref.id)}{const l = $derived(promiseLook[p.status])}
          <li>
            <span>Promised for {day(p.promised_on)}{p.amount ? `, ${money(p.amount)}` : ''}</span>
            <Pill tone={l.tone} icon={l.icon} label={l.label} />
          </li>{/each}
      </ul>
    {/if}
    <div class="act">
      <Button size="s" tone="dark" disabled={!next} onclick={(e) => draft(e.currentTarget)}>Draft reminder</Button>
      {#if next}<Button size="s" onclick={(e) => openRef(e.currentTarget, next.ref, next.number)}>
          {next.number}
        </Button>{/if}
    </div>
  </Panel>
  <Panel class="fx" r={36} fill="var(--well-2)" edge="none">
    <h3>Effect on cash</h3>
    <LateEffect customerId={id} name={d.summary.name} />
  </Panel>
{:else if q.error}<p role="alert">{q.error.message}</p>{/if}

<style>
  :global(.panel.cust) {
    padding: 18px 20px;
    display: grid;
    gap: 9px;
  }
  .h {
    display: flex;
    justify-content: space-between;
    gap: 10px;
    align-items: flex-start;
  }
  h2 {
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.026em;
    line-height: 1.15;
    min-width: 0;
    overflow-wrap: break-word;
  }
  .bal {
    display: flex;
    flex-wrap: wrap;
    gap: 26px;
  }
  .bal span {
    display: block;
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  .bal b {
    font-size: var(--t-figure);
    font-weight: 600;
    letter-spacing: -0.032em;
  }
  .late {
    color: var(--st-late);
  }
  .dim {
    font-size: var(--t-micro);
    color: var(--ink-3);
    margin-top: -5px;
  }
  .next {
    font-size: var(--t-label);
    line-height: 1.35;
  }
  li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    font-size: var(--t-label);
    min-height: 28px;
  }
  .act {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  :global(.panel.fx) {
    padding: 18px 20px;
  }
  h3 {
    font-size: var(--t-lead);
    font-weight: 600;
    letter-spacing: -0.02em;
    margin-bottom: 8px;
  }
</style>
