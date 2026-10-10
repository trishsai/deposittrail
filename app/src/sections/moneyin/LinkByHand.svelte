<script lang="ts">
  // Link records yourself: the bank side on the left, what it pays on the right. The engine adds
  // up the chosen records; a difference has to be named before it is saved.
  import { call } from '../../lib/api/client';
  import { sheetShape } from '../../lib/stage/layers.svelte';
  import type { EvidenceRow, RecordRef, RouteDetail } from '../../lib/api/types';
  import { count, day, money, plural, words } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Icon from '../../lib/ui/Icon.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import { matchDecision } from './decisions';
  import { untrack } from 'svelte';
  import { edges } from '../../lib/design/edges';

  let { d, onclose }: { d: RouteDetail; onclose: () => void } = $props();
  const business_id = app.business!.id;
  const fromPayout = untrack(() => d.ref.kind === 'payout');
  const stageRef = (stage: 'bank' | 'payout'): RecordRef | null =>
    untrack(() => d.route.stages.find((s) => s.stage === stage)?.ref ?? null);
  const startBank = untrack(() => (d.ref.kind === 'bank_transaction' ? d.ref : stageRef('bank')));
  const startPayout = untrack(() => (d.ref.kind === 'payout' ? d.ref : null));

  let side = $state<'invoices' | 'payouts' | 'bills'>('invoices'),
    bank = $state<number | null>(startBank?.id ?? null),
    chosen = $state<RecordRef[]>(startPayout ? [startPayout] : []),
    bankSearch = $state(''),
    recSearch = $state(''),
    name = $state(''),
    learn = $state(false),
    busy = $state(false);

  const banks = query('unmatched_list', () => ({ business_id, side: 'bank_deposits', page: { limit: 500 } }));
  const records = query('unmatched_list', () => ({ business_id, side, page: { limit: 500 } }));
  const match = (r: EvidenceRow, q: string) =>
    !q.trim() ||
    `${r.description} ${r.counterparty ?? ''} ${money(r.amount)} ${r.date ? day(r.date) : ''}`
      .toLowerCase()
      .includes(q.trim().toLowerCase());
  // The bank line that was opened stays in the list even when a proposal already claims it.
  const opened = query('rows_query', () =>
    startBank ? { business_id, query: { set: 'records', refs: [startBank] } } : null,
  );
  const bankRows = $derived.by(() => {
    const list = banks.data?.rows ?? [];
    const own = opened.data?.rows.filter((r) => !list.some((x) => x.ref.id === r.ref.id)) ?? [];
    return [...own, ...list].filter((r) => match(r, bankSearch)).slice(0, 120);
  });
  const recRows = $derived((records.data?.rows ?? []).filter((r) => match(r, recSearch)).slice(0, 120));
  const same = (a: RecordRef, b: RecordRef) => a.kind === b.kind && a.id === b.id;
  const picked = (r: RecordRef) => chosen.some((c) => same(c, r));
  function toggle(r: RecordRef) {
    chosen = picked(r) ? chosen.filter((c) => !same(c, r)) : [...chosen, r];
  }
  const bankRow = $derived(
    bankRows.find((r) => r.ref.id === bank) ??
      [...(opened.data?.rows ?? []), ...(banks.data?.rows ?? [])].find((r) => r.ref.id === bank) ??
      null,
  );
  // The engine adds up what was chosen.
  const sum = query('rows_query', () =>
    chosen.length ? { business_id, query: { set: 'records', refs: $state.snapshot(chosen) } } : null,
  );
  const total = $derived(chosen.length ? (sum.data?.total ?? null) : null);
  const target = $derived(bankRow?.amount ?? null);
  const verdict = $derived(
    !target || !total ? null : total.minor === target.minor ? 'exact' : total.minor < target.minor ? 'short' : 'over',
  );
  const mixed = $derived(new Set(chosen.map((c) => c.kind)).size > 1);
  // What the engine would make of it, before anything is saved.
  const change = $derived.by(() =>
    bank && chosen.length
      ? fromPayout && startPayout
        ? {
            anchor: startPayout,
            members: [{ ref: { kind: 'bank_transaction' as const, id: bank }, role: 'target' as const }],
          }
        : {
            anchor: { kind: 'bank_transaction' as const, id: bank },
            members: chosen.map((ref) => ({ ref: $state.snapshot(ref), role: 'source' as const })),
          }
      : null,
  );
  const preview = query('match_preview', () =>
    change && !mixed
      ? {
          business_id,
          match_group_id: d.status === 'proposed' ? d.match_group_id : null,
          note: name.trim() || null,
          ...change,
        }
      : null,
  );
  const rule = $derived(change && !mixed ? preview.data?.rule : null);
  const payoutsOnly = $derived(chosen.length > 0 && chosen.every((c) => c.kind === 'payout'));
  const needsName = $derived(verdict === 'short' || (verdict === 'over' && payoutsOnly));
  const ready = $derived(!!bankRow && chosen.length > 0 && !mixed && !(needsName && !name.trim()));

  async function save() {
    busy = true;
    const open = d.status === 'proposed' ? d.match_group_id : null;
    const note = name.trim() || null;
    const r = await matchDecision(
      business_id,
      () => call('match_correct', { business_id, match_group_id: open, note, learn: learn && !!rule, ...change! }),
      'Records linked.',
    );
    busy = false;
    if (r) onclose();
  }
  sheetShape(() => ({ size: 'large', ready: true, fill: true }));
</script>

<div class="hand">
  <header>
    <Button size="s" icon="back" onclick={onclose}>Back to the trail</Button>
    <h1>Link records by hand</h1>
  </header>
  <div class="cols">
    <section>
      <h2>Money received</h2>
      <input
        autocomplete="off"
        class="field"
        type="search"
        bind:value={bankSearch}
        placeholder="Search bank text or amount"
        aria-label="Search bank deposits"
      />
      <ul {@attach edges} role="radiogroup" aria-label="Bank deposit">
        {#each bankRows as r (r.ref.id)}<li>
            <label class={['pick', bank === r.ref.id && 'on']}>
              <input type="radio" name="bank" checked={bank === r.ref.id} onchange={() => (bank = r.ref.id)} />
              <span><b>{r.description}</b><small>{r.date ? day(r.date) : ''}</small></span>
              <b class="num">{money(r.amount)}</b>
            </label>
          </li>{:else}<li class="none">{banks.data ? 'No unmatched deposit fits that search.' : ''}</li>{/each}
      </ul>
    </section>
    <section>
      <h2>What it pays</h2>
      {#if fromPayout}
        <p class="fixed"><b>{d.route.title}</b><span class="num">{money(d.route.amount)}</span></p>
        <p class="hint">Choose the deposit that this payout arrived as.</p>
      {:else}
        <Segmented
          size="s"
          label="Kind of record"
          options={[
            { id: 'invoices', label: 'Invoices' },
            { id: 'payouts', label: 'Payouts' },
          ]}
          bind:value={side}
        />
        <input
          autocomplete="off"
          class="field"
          type="search"
          bind:value={recSearch}
          placeholder="Search name, number or amount"
          aria-label="Search records"
        />
        <ul {@attach edges} aria-label="Records">
          {#each recRows as r (r.ref.kind + r.ref.id)}<li>
              <label class={['pick', picked(r.ref) && 'on']}>
                <input type="checkbox" checked={picked(r.ref)} onchange={() => toggle(r.ref)} />
                <span>
                  <b>{r.description}</b><small>
                    {[r.counterparty, r.date && day(r.date)].filter(Boolean).join(', ')}
                  </small>
                </span>
                <b class="num">{money(r.amount)}</b>
              </label>
            </li>{:else}<li class="none">{records.data ? 'Nothing unpaid fits that search.' : ''}</li>{/each}
        </ul>
      {/if}
    </section>
  </div>
  <footer>
    <div class="sum" role="status">
      <span><small>Deposit</small><b class="num">{target ? money(target) : 'Choose one'}</b></span>
      <span>
        <small>{plural(chosen.length, 'record')} chosen</small>
        <b class="num">{total ? money(total) : 'None'}</b>
      </span>
      <span class="verdict {verdict ?? ''}">
        {#if verdict === 'exact'}<Icon name="check" size={15} w={2} />No difference
        {:else if verdict === 'short'}<Icon name="gap" size={15} w={2} />Less than the deposit. Name the difference to
          save.
        {:else if verdict === 'over'}<Icon name="gap" size={15} w={2} />{payoutsOnly
            ? 'More than the deposit. Name the difference to save.'
            : 'More than the deposit. It is applied in the order ticked, and the rest stays owing.'}
        {/if}
      </span>
    </div>
    {#if mixed}<p class="hint" role="alert">Choose one sort of record. Split the deposit to cover two sorts.</p>{/if}
    <div class="act">
      {#if needsName}<input
          autocomplete="off"
          class="field"
          bind:value={name}
          aria-label="Name the difference"
          placeholder="Name the difference, for example bank charge"
        />{/if}
      <label class="learn">
        <input
          type="checkbox"
          disabled={!rule}
          checked={learn && !!rule}
          onchange={(e) => (learn = e.currentTarget.checked)}
        />
        <span>
          Remember this for next time
          {#if rule}<small>{words(rule.description)}</small>
          {:else if change && preview.data?.no_rule_reason}<small>{preview.data.no_rule_reason}</small>{/if}
        </span>
      </label>
      <Button tone="dark" disabled={!ready} {busy} onclick={save}>Save match</Button>
    </div>
  </footer>
</div>

<style>
  section > .field {
    flex: none;
  }
  .hand {
    height: 100%;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr) auto;
    gap: 14px;
    padding: 22px 22px 18px;
    container: hand / size;
  }
  header {
    display: flex;
    align-items: center;
    gap: 16px;
    padding-right: 60px;
  }
  h1 {
    font-size: var(--t-figure);
    font-weight: 600;
    letter-spacing: -0.025em;
  }
  .cols {
    min-height: 0;
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 14px;
  }
  section {
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 9px;
    padding: 16px;
    border-radius: 30px;
    background: var(--well);
    --field-fill: var(--pearl);
  }
  h2 {
    font-size: var(--t-lead);
    font-weight: 600;
    letter-spacing: -0.02em;
  }
  ul {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  li {
    flex: none;
  }
  .pick,
  .fixed {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 10px;
    align-items: center;
    min-height: 48px;
    padding: 6px 13px;
    border-radius: 16px;
  }
  .fixed {
    grid-template-columns: minmax(0, 1fr) auto;
    background: var(--pearl);
    color: var(--on-pearl);
  }
  .on {
    background: var(--pearl);
    color: var(--on-pearl);
    box-shadow: 0 6px 16px -12px rgba(30, 30, 44, 0.5);
  }
  .pick:focus-within {
    outline: 2px solid var(--focus);
    outline-offset: -2px;
  }
  .pick span {
    display: grid;
    min-width: 0;
    font-size: var(--t-label);
  }
  .pick span b {
    font-weight: 560;
    overflow-wrap: anywhere;
    line-height: 1.3;
  }
  .pick > b,
  .fixed span {
    white-space: nowrap;
    font-weight: 600;
  }
  small {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .none,
  .hint {
    color: var(--ink-3);
    font-size: var(--t-label);
    padding: 6px 4px;
  }
  footer {
    display: grid;
    gap: 9px;
  }
  .sum {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 30px;
    padding: 0 6px;
  }
  .sum span {
    display: grid;
  }
  .sum b {
    font-size: var(--t-figure);
    font-weight: 600;
    letter-spacing: -0.032em;
  }
  .sum .verdict {
    display: flex;
    gap: 6px;
    align-items: center;
    font-size: var(--t-label);
    font-weight: 600;
    color: var(--ink-2);
    flex: 1;
    min-width: 200px;
  }
  .verdict.exact {
    color: var(--st-ok);
  }
  .verdict.short,
  .verdict.over {
    color: var(--st-unsure);
  }
  .act {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 9px;
  }
  .act .field {
    flex: 1;
    min-width: 200px;
    width: auto;
  }
  .learn {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: var(--t-label);
    margin-right: auto;
  }
  @container hand (max-width: 640px) {
    .cols {
      grid-template-columns: 1fr;
      overflow: auto;
    }
    section {
      min-height: 300px;
    }
  }
</style>
