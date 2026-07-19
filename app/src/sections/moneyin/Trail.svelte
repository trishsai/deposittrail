<script lang="ts">
  // The full route of one amount: what was opened, exact arithmetic, what happened when, and the
  // decision. Suggestions, hand links, splits and notes are all made from here.
  import { call } from '../../lib/api/client';
  import type { Decision, ExceptionSummary, RecordRef, RouteDetail } from '../../lib/api/types';
  import { openDrill, openRef } from '../../lib/evidence/open';
  import { day, money, plural, stamp, unbroken } from '../../lib/format';
  import Investigate from '../../lib/investigate/Investigate.svelte';
  import SourceLinks from '../../lib/investigate/SourceLinks.svelte';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Icon from '../../lib/ui/Icon.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import State from '../../lib/ui/State.svelte';
  import { broken, stageLook } from '../../lib/ui/route';
  import Candidates from './Candidates.svelte';
  import CaseTools from './CaseTools.svelte';
  import { matchDecision, undoDecision } from './decisions';
  import { findCase } from './findCase';
  import LinkByHand from './LinkByHand.svelte';
  import SplitMatch from './SplitMatch.svelte';
  import { untrack } from 'svelte';

  let { ref }: { ref: RecordRef; close: () => void } = $props();
  const business_id = app.business!.id;
  const q = query('route_get', () => ({ business_id, ref }));
  const d = $derived(q.data);
  let busy = $state(false),
    mode = $state<'trail' | 'hand'>('trail'),
    splitting = $state(false),
    learn = $state(false),
    review = $state.raw<ExceptionSummary | null>(null);

  // The review item about this record, for its note and snooze date.
  $effect(() => {
    void app.version;
    if (!d) return;
    const refs = [
      d.ref,
      ...d.route.stages.flatMap((s) => (s.ref && (s.stage === 'bank' || s.stage === 'payout') ? [s.ref] : [])),
    ];
    untrack(
      () =>
        void findCase(business_id, refs)
          .then((r) => (review = r))
          .catch(problem),
    );
  });

  const gap = $derived(d?.route.links.find(broken));
  const invoices = $derived(
    d?.lines.filter(
      (l) => l.ref && (l.kind === 'invoice' || l.ref.kind === 'invoice' || l.ref.kind === 'vendor_bill'),
    ) ?? [],
  );
  const suggesting = $derived(d?.status === 'proposed' || (d?.alternatives.length ?? 0) > 0);
  const slotted = $derived(!!d && (invoices.length > 0 || d.alternatives.length > 0) && d.status !== 'unmatched');
  const bankText = $derived(d?.bank_amount ? d.route.stages.find((s) => s.stage === 'bank')?.source_label : null);
  const similar = query('transactions_list', () =>
    bankText && d?.status === 'proposed'
      ? { business_id, filter: { search: bankText, direction: 'in' }, page: { limit: 1 } }
      : null,
  );
  const statement = $derived.by(() => {
    if (!d) return '';
    const last = d.route.stages.at(-1),
      before = d.route.stages.at(-2);
    const got = money(d.bank_amount ?? d.route.amount);
    if (d.status === 'proposed') {
      if (d.alternatives.length)
        return `${got} arrived. ${plural(d.alternatives.length + 1, 'explanation')} fit it. Choose the right one.`;
      if (invoices.length === 1 && invoices[0]!.label.includes('part payment'))
        return `${got} arrived. It looks like a part payment.`;
      if (invoices.length > 1) return `${got} arrived. ${plural(invoices.length, 'invoice')} add up to it.`;
      return `${got} arrived. One match is suggested for you to confirm.`;
    }
    if (d.status === 'unmatched' && d.bank_amount) return `${got} arrived. Nothing imported explains it.`;
    if (!d.bank_amount && before?.amount)
      return `${before.title === 'Payout' ? (d.route.stages[1]?.title ?? 'The processor') : before.title} sent ${money(before.amount)}. ${last?.state === 'in_transit' ? 'It has not reached the bank yet.' : 'The bank has no record of it.'}`;
    if (d.unexplained.minor)
      return `${got} reached the bank. ${money({ ...d.unexplained, minor: Math.abs(d.unexplained.minor) })} of it is not explained.`;
    return `${got} reached the bank and every dollar is explained.`;
  });

  async function approve(id: number) {
    busy = true;
    const remember = learn;
    const r = await matchDecision(
      business_id,
      () => call('match_approve', { business_id, match_group_id: id, learn: remember }),
      remember ? 'Match confirmed and the wording remembered.' : 'Match confirmed.',
    );
    busy = false;
    if (r) learn = false;
  }
  async function reject(id: number) {
    busy = true;
    await matchDecision(
      business_id,
      () => call('match_reject', { business_id, match_group_id: id }),
      'Match rejected. It will not be suggested again.',
    );
    busy = false;
  }

  const actions: Record<string, string> = {
    'match.approve': 'Confirmed the match',
    'match.reject': 'Rejected the match',
    'match.correct': 'Linked records by hand',
    'match.split': 'Split the match',
  };
  const undoable = (x: Decision) =>
    !x.undone_at && (x.state === 'approved' || x.state === 'rejected') && x.action.startsWith('match.');
  async function undo(x: Decision) {
    busy = true;
    await undoDecision(business_id, x.id);
    busy = false;
  }
  const openLine = (el: HTMLElement | null, l: RouteDetail['lines'][number]) =>
    l.drill ? void openDrill(el, l.drill, l.label) : l.ref ? void openRef(el, l.ref, l.label) : undefined;
  const canSplit = $derived(
    !!d && invoices.length > 1 && !!d.match_group_id && !!d.bank_amount && d.status !== 'rejected',
  );
  const canLink = $derived(!!d && d.status !== 'approved' && d.status !== 'auto_confirmed');
</script>

{#if d && mode === 'hand'}
  <LinkByHand {d} onclose={() => (mode = 'trail')} />
{:else if d}
  <div class="trail">
    <section class="main">
      <Panel class="lead" r={40} fill="var(--satin)" edge="var(--ring-soft)">
        <header>
          <h1>{statement}</h1>
          <p>{d.route.title}, {day(d.route.date, app.business?.as_of_date ?? undefined)}. {gap?.explanation ?? ''}</p>
        </header>
        <ol class="route">
          {#each d.route.stages as s, i (s.stage)}
            <li class={{ void: !s.amount }}>
              <span class="mat {stageLook[s.stage].mat}"></span>
              <span class="hd">
                <span class="t">
                  {unbroken(s.title)} <em>{s.date ? (s.amount ? '' : 'Due ') + day(s.date) : ''}</em>
                </span>
                <Icon name={stageLook[s.stage].icon} size={18} />
              </span>
              <b class="num">{s.amount ? money(s.amount) : 'No record'}</b>
              <small>{s.source_label}</small>
            </li>
            {#if i < d.route.links.length}<i class={{ cut: broken(d.route.links[i]) }}>
                {#if broken(d.route.links[i])}<Icon name="gap" size={20} w={2} />{/if}
              </i>{/if}
          {/each}
        </ol>
      </Panel>

      <div class="body">
        {#if slotted}
          <Candidates {d} {busy} onchoose={approve} onreject={reject} />
          {#if d.status === 'proposed'}
            <label class="learn">
              <input type="checkbox" bind:checked={learn} />
              <span>
                <b>Remember this</b>
                Bank lines worded like “{bankText}” would be suggested the same way next time. Nothing is confirmed
                without you.
                {#if similar.data}<em>{plural(similar.data.total_count, 'bank line')} read like this today.</em>{/if}
              </span>
            </label>
          {/if}
        {/if}

        {#if splitting && canSplit}
          <SplitMatch {d} lines={invoices} onclose={() => (splitting = false)} />
        {/if}

        <h2>How the amount adds up</h2>
        <table>
          <tbody>
            {#each d.lines.filter((l) => l.kind !== 'unexplained') as l, i (i)}
              <tr>
                <th scope="row">
                  {#if l.ref || l.drill}<button class="lk" onclick={(e) => openLine(e.currentTarget.closest('tr'), l)}>
                      {l.label}
                    </button>
                  {:else}{l.label}{/if}
                </th>
                <td><SourceLinks sources={l.sources} /></td>
                <td class="num a">{money({ ...l.amount, minor: l.amount.minor * l.sign })}</td>
              </tr>
            {/each}
            <tr class="total">
              <th scope="row">{d.bank_amount ? 'Bank deposit' : 'Payout amount'}</th><td></td><td class="num a">
                {money(d.bank_amount ?? d.route.amount)}
              </td>
            </tr>
          </tbody>
          {#if d.unexplained.minor}<tfoot>
              <tr>
                <th scope="row">Still unexplained</th><td>{gap?.explanation ?? ''}</td><td class="num a">
                  {money(d.unexplained)}
                </td>
              </tr>
            </tfoot>{/if}
        </table>
        {#if d.reasons.length && !slotted}<h2 class="why">Why these belong together</h2>
          <ul class="reasons">
            {#each d.reasons as r (r.code)}<li>
                <Icon name={r.weight_ppm < 0 ? 'x' : 'check'} size={15} w={2} />{r.text}
              </li>{/each}
          </ul>{/if}
      </div>
    </section>

    <aside>
      <Panel class="side" r={34} fill="var(--well)" edge="none">
        <h2>What happened when</h2>
        <ol class="time">
          {#each d.timeline as t, i (i)}<li class={t.state}>
              <span class="dot"></span><b>{t.at ? stamp(t.at) : day(t.date)}</b><span>{t.label}</span>
            </li>{/each}
        </ol>
      </Panel>
      {#if d.missing_links.length}
        <Panel class="side ask" r={34} fill="var(--well-2)" edge="none">
          <h2>What is missing</h2>
          {#each d.missing_links as m (m.stage)}<p>
              {m.message}{m.needs_import ? ` Import ${m.needs_import} to close this gap.` : ''}
            </p>{/each}
        </Panel>
      {/if}
      <Panel class="side" r={34} fill="var(--well)" edge="none"><Investigate context={d.ref} /></Panel>
      {#if review}
        <Panel class="side" r={34} fill="var(--well-2)" edge="none"><CaseTools item={review} /></Panel>
      {/if}
      {#if d.decisions.length}
        <Panel class="side" r={34} fill="var(--well-2)" edge="none">
          <h2>Your decisions</h2>
          <ul class="hist">
            {#each d.decisions as x (x.id)}<li>
                <span>
                  <b>{actions[x.action] ?? x.action}</b>
                  <small>
                    {stamp(x.decided_at ?? x.created_at)}{x.undone_at ? ' · undone' : ''}{x.note ? ` · ${x.note}` : ''}
                  </small>
                </span>
                {#if undoable(x)}<Button size="s" disabled={busy} onclick={() => undo(x)}>Undo</Button>{/if}
              </li>{/each}
          </ul>
        </Panel>
      {/if}
    </aside>

    <footer>
      <span class="state"><State state={d.route.state} /></span>
      {#if canSplit}<Button onclick={() => (splitting = !splitting)} aria-pressed={splitting}>Split</Button>{/if}
      {#if canLink}<Button onclick={() => (mode = 'hand')}>Link by hand</Button>{/if}
      {#if d.match_group_id && !slotted && (d.status === 'proposed' || d.status === 'auto_confirmed')}
        {const id = $derived(d.match_group_id)}
        <Button disabled={busy} onclick={() => reject(id)}>Not a match</Button>
        {#if d.status === 'proposed'}
          <Button tone="dark" {busy} onclick={() => approve(id)}>Confirm match</Button>
        {/if}
      {:else if d.match_group_id && d.status === 'auto_confirmed' && slotted}
        {const id = $derived(d.match_group_id)}
        <Button disabled={busy} onclick={() => reject(id)}>Not a match</Button>
      {/if}
    </footer>
  </div>
{:else if q.error}<p class="fail" role="alert">{q.error.message}</p>{/if}

<style>
  .trail {
    container: trail / size;
    height: 100%;
    display: grid;
    grid-template: minmax(0, 1fr) auto / minmax(0, 1fr) 330px;
    gap: 0 14px;
    padding: 12px 14px 20px 12px;
    color: var(--ink);
  }
  .main {
    min-height: 0;
    min-width: 0;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  .main > :global(*) {
    flex: none;
  }
  .trail :global(.lead) {
    padding: 30px 28px 26px 30px;
  }
  h1 {
    font-size: 2.125rem;
    font-weight: 600;
    letter-spacing: -0.033em;
    word-spacing: 0.04em;
    line-height: 1.08;
    max-width: 19em;
    text-wrap: balance;
  }
  header p {
    color: var(--ink-2);
    margin-top: 10px;
    font-size: 0.9375rem;
  }
  h2 {
    font-size: 1.0625rem;
    font-weight: 600;
    letter-spacing: -0.02em;
  }
  .route {
    display: flex;
    align-items: center;
    margin-top: 24px;
  }
  .route li {
    position: relative;
    isolation: isolate;
    flex: 1;
    min-width: 0;
    align-self: stretch;
    min-height: 118px;
    border-radius: 22px;
    padding: 13px 14px 12px;
    display: flex;
    flex-direction: column;
    color: #1a1a1b;
    box-shadow: 0 10px 24px -16px rgba(50, 50, 70, 0.5);
  }
  .mat {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    z-index: -1;
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.95),
      inset 0 0 0 1px rgba(255, 255, 255, 0.5);
  }
  .hd {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 6px;
  }
  .hd :global(svg) {
    flex: none;
  }
  .t {
    font: 360 0.9375rem/1.2 var(--serif);
    min-width: 0;
  }
  .t em {
    display: inline-block;
    font-style: normal;
    opacity: 0.55;
  }
  .route li > b {
    margin-top: auto;
    padding-top: 10px;
    font-size: 1.125rem;
    font-weight: 600;
    letter-spacing: -0.028em;
    white-space: nowrap;
  }
  .route li > small {
    font-size: var(--t-micro);
    opacity: 0.66;
    line-height: 1.3;
    overflow-wrap: anywhere;
  }
  .route > i {
    width: 26px;
    height: 2px;
    background: var(--graphite);
    flex: none;
  }
  .route > i.cut {
    width: 52px;
    background: none;
    display: grid;
    place-items: center;
    color: var(--st-unsure);
  }
  .void {
    color: var(--ink) !important;
    box-shadow: none !important;
  }
  .void .mat {
    background: none;
    box-shadow: none;
    border: 1.5px dashed var(--ink-faint);
  }
  .body {
    padding: 0 12px 0 22px;
    display: grid;
    gap: 14px;
    align-content: start;
  }
  .body h2 {
    margin: 4px 0 -6px;
  }
  .learn {
    display: flex;
    gap: 11px;
    align-items: flex-start;
    font-size: var(--t-label);
    color: var(--ink-2);
    padding: 0 6px;
  }
  .learn input {
    width: 17px;
    height: 17px;
    margin-top: 1px;
    accent-color: var(--graphite);
  }
  .learn b {
    display: block;
    color: var(--ink);
  }
  .learn em {
    font-style: normal;
    color: var(--ink-3);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    margin-top: 0;
  }
  th,
  td {
    height: 38px;
    text-align: left;
    font-weight: 500;
    border-bottom: 1px solid var(--line);
    padding: 0 8px 0 0;
  }
  th {
    width: 38%;
  }
  td {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .a {
    text-align: right;
    color: var(--ink);
    font-size: var(--t-body);
    font-weight: 560;
    padding: 0;
  }
  .total > * {
    font-weight: 640;
    color: var(--ink);
  }
  .lk {
    text-decoration: underline;
    text-decoration-color: var(--ink-faint);
    text-underline-offset: 3px;
  }
  tfoot th,
  tfoot td {
    border: 0;
    color: var(--st-unsure);
    font-weight: 620;
  }
  tfoot .a {
    font-size: 1.0625rem;
    color: var(--st-unsure);
  }
  .why {
    margin-top: 22px;
  }
  .reasons {
    display: grid;
    gap: 7px;
    margin: 10px 0 12px;
    color: var(--ink-2);
    font-size: var(--t-label);
  }
  .reasons li {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  aside {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 58px;
    min-height: 0;
    overflow: auto;
    border-radius: 34px;
  }
  aside > :global(*) {
    flex: none;
  }
  .trail :global(.side) {
    padding: 20px;
  }
  .time {
    margin-top: 16px;
    display: grid;
    gap: 15px;
  }
  .time li {
    position: relative;
    padding-left: 24px;
    display: grid;
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  .time b {
    font-weight: 600;
    color: var(--ink);
    font-size: var(--t-label);
  }
  .dot {
    position: absolute;
    left: 2px;
    top: 5px;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--graphite);
  }
  .time li:not(:last-child)::before {
    content: '';
    position: absolute;
    left: 5.75px;
    top: 18px;
    bottom: -16px;
    width: 1.5px;
    background: var(--bar-2);
  }
  .missing .dot,
  .uncertain .dot,
  .in_transit .dot {
    background: none;
    box-shadow: inset 0 0 0 2px var(--st-unsure);
  }
  .trail :global(.ask p) {
    color: var(--ink-2);
    font-size: var(--t-label);
    margin-top: 6px;
  }
  footer {
    grid-column: 1/3;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 7px;
    padding: 16px 8px 0 28px;
    min-height: 56px;
  }
  .state {
    margin-right: auto;
  }
  .hist {
    display: grid;
    gap: 9px;
    margin-top: 12px;
    font-size: var(--t-label);
  }
  .hist li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }
  .hist small {
    display: block;
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .fail {
    padding: 40px;
    color: var(--ink-2);
  }
  @media (max-width: 1100px) {
    .route {
      flex-wrap: wrap;
      gap: 8px;
    }
    .route li {
      flex: 1 1 40%;
    }
    .route > i,
    .route > i.cut {
      display: none;
    }
    .trail {
      grid-template: minmax(0, 1fr) auto / minmax(0, 1fr) 290px;
    }
  }
</style>
