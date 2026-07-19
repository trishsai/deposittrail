<script lang="ts">
  // One review item: what happened, why it matters now, the evidence and what to do. After a
  // decision the next open item is offered in place.
  import { call } from '../../lib/api/client';
  import type { ExceptionSummary, RecordRef } from '../../lib/api/types';
  import { openRef } from '../../lib/evidence/open';
  import { day, figure, money, plural, stamp } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import Investigate from '../../lib/investigate/Investigate.svelte';
  import SourceLinks from '../../lib/investigate/SourceLinks.svelte';
  import CaseTools from './CaseTools.svelte';
  import { kinds, severity } from './cases';
  import { caseDecision, leaveFor, matchDecision } from './decisions';
  import { untrack } from 'svelte';

  let { ref, close }: { ref: RecordRef; close: () => void } = $props();
  const business_id = app.business!.id;
  let id = $state(untrack(() => ref.id)),
    done = $state(''),
    busy = $state(false),
    closing = $state(''),
    box: HTMLElement | undefined = $state();
  const q = query('exception_get', () => ({ business_id, id }));
  const queue = query('exceptions_list', () => ({ business_id, status: 'open', page: { limit: 2 } }));
  const d = $derived(q.data?.summary.id === id ? q.data : null);
  const item = $derived(d?.summary);
  const kind = $derived(item ? kinds[item.kind] : null);
  const next = $derived(queue.data?.rows.find((e) => e.id !== id));
  const history = {
    found: 'Found',
    resolve: 'Resolved',
    dismiss: 'Dismissed',
    snooze: 'Snoozed',
    reopen: 'Reopened',
    resolved: 'Resolved',
    dismissed: 'Dismissed',
    snoozed: 'Snoozed',
    reopened: 'Reopened',
    noted: 'Note saved',
    note: 'Note saved',
  } as Record<string, string>;
  const trail = $derived(d && ['bank_transaction', 'payout', 'sale', 'match_group'].includes(d.subject.kind));

  async function decide(what: 'resolve' | 'dismiss') {
    busy = true;
    const note = closing.trim() || item!.note || null;
    const r = await caseDecision(
      business_id,
      () => call(what === 'resolve' ? 'exception_resolve' : 'exception_dismiss', { business_id, id, note }),
      what === 'resolve' ? 'Marked resolved.' : 'Dismissed.',
    );
    busy = false;
    if (r) done = what === 'resolve' ? 'Resolved' : 'Dismissed';
  }
  async function reopen() {
    busy = true;
    if (await caseDecision(business_id, () => call('exception_reopen', { business_id, id }), 'Reopened.')) done = '';
    busy = false;
  }
  async function approve(group: number) {
    busy = true;
    const r = await matchDecision(
      business_id,
      () => call('match_approve', { business_id, match_group_id: group }),
      'Match confirmed.',
    );
    busy = false;
    if (r) done = 'Confirmed';
  }
  function openNext(n: ExceptionSummary) {
    done = '';
    closing = '';
    id = n.id;
    box?.scrollTo(0, 0);
  }
  const suggested = $derived(d?.actions.filter((a) => a.op === 'match_approve') ?? []);
</script>

{#if item && d && kind}
  <div class="case" bind:this={box}>
    <div class="grid">
      <section class="main">
        <Panel class="lead" r={40} fill="var(--satin)" edge="var(--ring-soft)">
          <p class="kicker">
            <span class="sev {item.severity}">{severity[item.severity].label}</span>
            <span>{kind.label}</span>
            {#if item.status !== 'open'}<span>
                · {item.status}{item.status === 'snoozed' && item.snooze_until
                  ? ` until ${day(item.snooze_until)}`
                  : ''}
              </span>{/if}
          </p>
          <h1>{item.title}</h1>
          <p class="sum">{item.summary}</p>
        </Panel>
        <div class="block">
          <h2>Why it matters now</h2>
          {#if d.figures.length}<dl class="figs">
              {#each d.figures as f (f.label)}<div>
                  <dt>{f.label}</dt>
                  <dd class="num">{figure(f.value)}</dd>
                </div>{/each}
            </dl>{/if}
          <p>{d.score_explanation}</p>
          {#if d.explanation !== item.summary}<p>{d.explanation}</p>{/if}
        </div>
        <div class="block">
          <h2>Evidence</h2>
          {#if d.evidence.length}
            <ul class="ev">
              {#each d.evidence.slice(0, 40) as r (r.ref.kind + r.ref.id)}<li>
                  <button class="row" onclick={(e) => openRef(e.currentTarget, r.ref, r.description)}>
                    <span class="when num">{r.date ? day(r.date, app.business?.as_of_date ?? undefined) : ''}</span>
                    <span class="what">
                      <b>{r.description}</b>{#if r.counterparty}<small>{r.counterparty}</small>{/if}
                    </span>
                    <b class="num">{money(r.amount)}</b>
                  </button>
                  <SourceLinks sources={r.sources} max={1} />
                </li>{/each}
            </ul>
            {#if d.evidence.length > 40}<p>{plural(d.evidence.length - 40, 'more record')} in the money trail.</p>{/if}
          {:else}<p>
              This item comes from a comparison across several records. The explanation above states what was compared.
            </p>{/if}
        </div>
        <div class="block">
          <h2>What to do</h2>
          <p>{kind.todo}</p>
          <div class="acts">
            {#if trail}<Button size="s" tone="dark" onclick={(e) => openRef(e.currentTarget, d.subject, item.title)}>
                Open the money trail
              </Button>{/if}
            {#if kind.go}<Button size="s" onclick={() => leaveFor(kind.go![0])}>{kind.go[1]}</Button>{/if}
            {#if item.status === 'open'}
              {#each suggested as s, i (i)}<Button
                  size="s"
                  {busy}
                  onclick={() => approve((s.args as { match_group_id: number }).match_group_id)}
                >
                  {s.label}
                </Button>{/each}
            {/if}
          </div>
        </div>
      </section>

      <aside>
        <Panel class="side" r={34} fill="var(--well)" edge="none">
          <Investigate context={d.subject.kind === 'processor' ? null : d.subject} />
        </Panel>
        <Panel class="side" r={34} fill="var(--well-2)" edge="none">
          <CaseTools {item} ondecided={(w) => (done = w)} />
        </Panel>
        <Panel class="side" r={34} fill="var(--well-2)" edge="none">
          <h2>History</h2>
          <ul class="hist">
            {#each d.history as h, i (i)}<li>
                <b>{history[h.action.split('.').at(-1)!] ?? h.action}</b><small>
                  {stamp(h.at)}{h.note ? ` · ${h.note}` : ''}
                </small>
              </li>{/each}
          </ul>
        </Panel>
      </aside>
    </div>

    <footer>
      {#if done}
        <p class="donemsg" role="status">
          <b>{done}.</b>
          {next ? `Next: ${next.title}` : 'Nothing else needs a decision.'}
        </p>
        {#if next}<Button tone="dark" onclick={() => openNext(next)}>Open next item</Button>{/if}
        <Button onclick={close}>Close</Button>
      {:else if item.status !== 'open'}
        <p class="donemsg">This item is {item.status}.</p>
        <Button tone="dark" {busy} onclick={reopen}>Reopen</Button>
      {:else}
        <label class="why">
          <span class="vh">Note to keep with your decision</span><input
            bind:value={closing}
            placeholder="Note to keep with the decision (optional)"
          />
        </label>
        <Button disabled={busy} onclick={() => decide('dismiss')}>Dismiss</Button>
        <Button tone="dark" {busy} onclick={() => decide('resolve')}>Mark resolved</Button>
      {/if}
    </footer>
  </div>
{:else if q.error}<p class="fail" role="alert">{q.error.message}</p>{/if}

<style>
  .case {
    height: 100%;
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto;
    padding: 12px 14px 16px 12px;
    container: case / size;
  }
  .grid {
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 320px;
    gap: 14px;
  }
  .main,
  aside {
    min-height: 0;
    overflow: auto;
  }
  .main {
    display: flex;
    flex-direction: column;
    gap: 22px;
  }
  .main > :global(*) {
    flex: none;
  }
  aside {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 58px;
    border-radius: 34px;
  }
  aside > :global(*) {
    flex: none;
  }
  .case :global(.lead) {
    padding: 26px 30px 24px;
  }
  .case :global(.side) {
    padding: 20px;
  }
  .kicker {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  .sev {
    padding: 3px 11px;
    border-radius: 99px;
    font-weight: 600;
    font-size: var(--t-micro);
    background: var(--pearl);
    color: var(--on-pearl);
  }
  .sev.urgent {
    background: var(--graphite);
    color: var(--on-graphite);
  }
  h1 {
    font-size: 1.75rem;
    font-weight: 600;
    letter-spacing: -0.03em;
    line-height: 1.12;
    margin-top: 10px;
    text-wrap: balance;
  }
  .sum {
    color: var(--ink-2);
    margin-top: 10px;
    max-width: 68ch;
    font-size: 0.9375rem;
  }
  .block {
    padding: 0 26px;
    display: grid;
    gap: 8px;
  }
  .block > p {
    color: var(--ink-2);
    max-width: 70ch;
  }
  h2 {
    font-size: 1.0625rem;
    font-weight: 600;
    letter-spacing: -0.02em;
  }
  .figs {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 36px;
    margin: 0;
  }
  dt {
    font-size: var(--t-label);
    color: var(--ink-3);
  }
  dd {
    margin: 0;
    font-size: var(--t-figure);
    font-weight: 600;
    letter-spacing: -0.03em;
  }
  .ev li {
    border-bottom: 1px solid var(--line);
    padding-bottom: 5px;
  }
  .row {
    display: grid;
    grid-template-columns: 74px minmax(0, 1fr) auto;
    gap: 10px;
    align-items: center;
    width: 100%;
    min-height: 42px;
  }
  .when {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .what {
    display: grid;
    min-width: 0;
  }
  .what b {
    font-weight: 560;
    overflow-wrap: anywhere;
  }
  .what small,
  .hist small {
    color: var(--ink-3);
    font-size: var(--t-micro);
    display: block;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 7px;
  }
  .hist {
    display: grid;
    gap: 8px;
    margin-top: 10px;
    font-size: var(--t-label);
  }
  footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    padding: 14px 6px 0 26px;
    min-height: 54px;
  }
  .donemsg {
    margin-right: auto;
    color: var(--ink-2);
    min-width: 0;
  }
  .why {
    flex: 1;
    margin-right: auto;
    max-width: 440px;
  }
  .why input {
    width: 100%;
    height: 40px;
    border: 0;
    border-radius: 99px;
    padding: 0 16px;
    background: var(--sheet-2);
    color: var(--ink);
    user-select: text;
    -webkit-user-select: text;
  }
  .fail {
    padding: 40px;
    color: var(--ink-2);
  }
  @container case (max-width: 800px) {
    .grid {
      display: block;
      overflow: auto;
    }
    .main,
    aside {
      overflow: visible;
    }
    aside {
      margin-top: 16px;
    }
  }
</style>
