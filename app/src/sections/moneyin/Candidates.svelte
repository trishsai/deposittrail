<script lang="ts">
  // The possible explanations of one deposit, side by side: the records as cards slotted into the
  // amount, reasons for and against, and what is left over according to the engine.
  import type { MatchMember, MatchReason, Money, RecordRef, RouteDetail } from '../../lib/api/types';
  import { openRef } from '../../lib/evidence/open';
  import { day, money, plural } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Icon from '../../lib/ui/Icon.svelte';

  let {
    d,
    busy,
    onchoose,
    onreject,
  }: { d: RouteDetail; busy: boolean; onchoose: (group: number) => void; onreject: (group: number) => void } = $props();

  interface Slip {
    ref: RecordRef;
    label: string;
    date: string | null;
    amount: Money;
  }
  interface Option {
    group: number | null;
    slips: Slip[];
    difference: Money;
    reasons: MatchReason[];
  }
  const options = $derived.by((): Option[] => {
    const current: Option = {
      group: d.match_group_id,
      slips: d.lines
        .filter((l) => l.ref && l.kind !== 'unexplained')
        .map((l) => ({
          ref: l.ref!,
          label: l.label,
          date: d.timeline.find((t) => t.ref?.id === l.ref!.id && t.ref.kind === l.ref!.kind)?.date ?? null,
          amount: l.amount,
        })),
      difference: d.unexplained,
      reasons: d.reasons,
    };
    const others = d.alternatives.map((a) => ({
      group: a.match_group_id,
      slips: a.members.filter((m: MatchMember) => m.role !== 'target'),
      difference: a.difference,
      reasons: a.reasons,
    }));
    return [current, ...others];
  });

  // Who each record belongs to, and what the engine says is still owed on it.
  const refs = $derived(
    options.flatMap((o) => o.slips.map((s) => s.ref)).filter((r) => r.kind === 'invoice' || r.kind === 'vendor_bill'),
  );
  const rows = query('rows_query', () =>
    refs.length ? { business_id: app.business!.id, query: { set: 'records', refs } } : null,
  );
  const who = (r: RecordRef) => rows.data?.rows.find((x) => x.ref.id === r.id && x.ref.kind === r.kind);
  const several = $derived(options.length > 1);
  const proposed = $derived(d.status === 'proposed');
  function owing(row: { amount: Money } | undefined, s: Slip): string {
    const owed = row ? Math.abs(row.amount.minor) : null;
    const left = row && { ...row.amount, minor: owed! };
    if (!proposed && left) return owed ? `${money(left)} still owed` : 'Paid in full';
    if (left && owed! > Math.abs(s.amount.minor)) return `Part of ${money(left)} owed`;
    return s.date ? `Dated ${day(s.date)}` : '';
  }
</script>

<div class="options">
  {#each options as o, i (o.group)}
    <article>
      <header>
        <h3 aria-level="2">
          {several ? `Option ${i + 1}` : proposed ? 'What this deposit would pay' : 'What this deposit paid'}
        </h3>
        <span>{plural(o.slips.length, 'record')}</span>
      </header>
      <div class="tray">
        {#each o.slips as s (s.ref.kind + s.ref.id)}
          {const row = $derived(who(s.ref))}
          <button class="slip m-champagne" onclick={(e) => openRef(e.currentTarget, s.ref, s.label)}>
            <span class="t">{s.label.replace(/ from .*$/, '').replace(/, part payment$/, '')}</span>
            {#if row?.counterparty}<span class="c">{row.counterparty}</span>{/if}
            <b class="num">{money(s.amount)}</b>
            <span class="c">{owing(row, s)}</span>
          </button>
        {/each}
      </div>
      <p class="total num">
        <span>Deposit <b>{money(d.bank_amount ?? d.route.amount)}</b></span>
        {#if o.difference.minor}
          <span class="off">
            <Icon name="gap" size={14} w={2} />{money({ ...o.difference, minor: Math.abs(o.difference.minor) })} not explained
          </span>
        {:else}
          <span class="ok"><Icon name="check" size={14} w={2} />Adds up exactly</span>
        {/if}
      </p>
      <ul class="reasons">
        {#each o.reasons as r (r.code)}
          <li class={{ against: r.weight_ppm < 0 }}>
            <Icon name={r.weight_ppm < 0 ? 'x' : 'check'} size={14} w={2} />
            <span><span class="vh">{r.weight_ppm < 0 ? 'Against: ' : 'For: '}</span>{r.text}</span>
          </li>
        {/each}
      </ul>
      {#if d.status === 'proposed' && o.group}
        {const g = $derived(o.group)}
        <div class="btns">
          <Button size="s" tone={several ? 'pearl' : 'dark'} {busy} onclick={() => onchoose(g)}>
            {several ? `Choose option ${i + 1}` : 'Confirm match'}
          </Button>
          <Button size="s" tone="quiet" disabled={busy} onclick={() => onreject(g)}>Not a match</Button>
        </div>
      {/if}
    </article>
  {/each}
</div>

<style>
  .options {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 280px), 1fr));
    gap: 10px;
  }
  article {
    background: var(--sheet-2);
    border-radius: 28px;
    padding: 16px;
    display: grid;
    gap: 11px;
    align-content: start;
    min-width: 0;
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 8px;
    padding: 0 4px;
  }
  h3 {
    font-size: var(--t-lead);
    font-weight: 600;
  }
  header span {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .tray {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding: 7px;
    border-radius: 22px;
    background: var(--well);
    box-shadow: inset 0 2px 6px -3px rgba(30, 30, 44, 0.25);
  }
  .slip {
    flex: 1 1 140px;
    display: grid;
    gap: 2px;
    align-content: start;
    padding: 11px 13px;
    border-radius: 16px;
    color: var(--on-mat);
    text-align: left;
    box-shadow: 0 6px 14px -10px rgba(50, 50, 70, 0.55);
    animation: slot var(--d-open) var(--drawer) both;
  }
  .slip:nth-child(2) {
    animation-delay: var(--stagger);
  }
  .slip:nth-child(3) {
    animation-delay: calc(var(--stagger) * 2);
  }
  @keyframes slot {
    from {
      opacity: 0;
      transform: translateY(-10px);
    }
  }
  .t {
    font: 360 var(--t-lead)/1.2 var(--serif);
    overflow-wrap: anywhere;
  }
  .c {
    font-size: var(--t-micro);
    color: rgba(26, 26, 27, 0.68);
    line-height: 1.3;
  }
  .slip b {
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.028em;
  }
  .total {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 4px 10px;
    padding: 0 4px;
    font-size: var(--t-label);
  }
  .total b {
    font-size: var(--t-body);
  }
  .ok,
  .off {
    display: inline-flex;
    gap: 5px;
    align-items: center;
    font-weight: 600;
    color: var(--st-ok);
  }
  .off {
    color: var(--st-unsure);
  }
  .reasons {
    display: grid;
    gap: 5px;
    padding: 0 4px;
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  .reasons li {
    display: flex;
    gap: 7px;
    line-height: 1.35;
  }
  .reasons :global(svg) {
    margin-top: 2px;
  }
  .against {
    color: var(--st-unsure);
  }
  .btns {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
</style>
