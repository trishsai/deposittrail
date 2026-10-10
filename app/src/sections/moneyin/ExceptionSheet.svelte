<script lang="ts">
  // One review item: what happened, why it matters now, the evidence and what to do. After a
  // decision the next open item is offered in place.
  import { call } from '../../lib/api/client';
  import type { ExceptionSummary, RecordRef } from '../../lib/api/types';
  import { openRef } from '../../lib/evidence/open';
  import { day, figure, money, plural, stamp, words } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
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
    note = $state('');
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
    const r = await caseDecision(
      business_id,
      () =>
        call(what === 'resolve' ? 'exception_resolve' : 'exception_dismiss', {
          business_id,
          id,
          note: note.trim() || null,
        }),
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
    id = n.id;
  }
  const suggested = $derived(d?.actions.filter((a) => a.op === 'match_approve') ?? []);
</script>

<SheetFrame
  title={item && d ? words(item.title, app.business?.as_of_date ?? undefined) : 'Review item'}
  ready={!!d || !!q.error}
  lead={d ? lead : undefined}
  side={d ? aside : undefined}
  footer={d ? decisions : undefined}
>
  {#if item && d && kind}
    <div class="stack">
      <section class="well">
        <h2>Why it matters now</h2>
        <p>{words(d.explanation || item.summary, app.business?.as_of_date ?? undefined)}</p>
        {#if d.figures.length}<dl class="figs">
            {#each d.figures as f (f.label)}<div>
                <dt>{f.label}</dt>
                <dd class="num">{f.value.type === 'money' ? money(f.value.money) : figure(f.value)}</dd>
              </div>{/each}
          </dl>{/if}
        <details>
          <summary>How this is ranked</summary>
          <p>{words(d.score_explanation, app.business?.as_of_date ?? undefined)}</p>
          <p class="sum">{d.score_detail}</p>
        </details>
      </section>
      <section class="well">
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
      </section>
      <section class="well">
        <h2>Evidence</h2>
        {#if d.evidence.length}
          <ul class="ev">
            {#each d.evidence.slice(0, 40) as r (r.ref.kind + r.ref.id)}<li>
                <button class="row hov" onclick={(e) => openRef(e.currentTarget, r.ref, r.description)}>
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
      </section>
    </div>
  {:else if q.error}<p class="note" role="alert">{q.error.message}</p>
  {:else}<p class="note loading" role="status">Gathering the evidence</p>{/if}
</SheetFrame>

{#snippet lead()}
  {#if item && kind}
    <p class="kicker">
      <span class="sev {item.severity}">{severity[item.severity].label}</span>
      <span>{kind.label}</span>
      {#if item.status !== 'open'}<span class="sev">
          {history[item.status]}{item.status === 'snoozed' && item.snooze_until
            ? ` until ${day(item.snooze_until)}`
            : ''}
        </span>{/if}
    </p>
  {/if}
{/snippet}

{#snippet aside()}
  {#if item && d}
    <Panel class="pad tile" r={28} fill="var(--well)" edge="none">
      <Investigate context={d.subject.kind === 'processor' ? null : d.subject} />
    </Panel>
    <Panel class="pad tile" r={28} fill="var(--well-2)" edge="none">
      <CaseTools {item} bind:draft={note} ondecided={(w) => (done = w)} />
    </Panel>
    <Panel class="pad tile" r={28} fill="var(--well-2)" edge="none">
      <h2>History</h2>
      <ul class="hist">
        {#each d.history as h, i (i)}<li>
            <b>{history[h.action.split('.').at(-1)!] ?? h.action}</b>
            <small>{stamp(h.at)}</small>
            {#if h.note}<small>{h.note}</small>{/if}
          </li>{/each}
      </ul>
    </Panel>
  {/if}
{/snippet}

{#snippet decisions()}
  {#if item}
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
      <Button disabled={busy} onclick={() => decide('dismiss')}>Dismiss</Button>
      <Button tone="dark" {busy} onclick={() => decide('resolve')}>Mark resolved</Button>
    {/if}
  {/if}
{/snippet}

<style>
  .loading {
    min-height: 360px;
    padding: 12px 18px;
  }
  .stack {
    display: grid;
    gap: 10px;
  }
  .stack > .well + .well {
    margin-top: 0;
  }
  .well > p {
    color: var(--ink-2);
    max-width: 70ch;
    margin-bottom: 10px;
  }
  details p {
    color: var(--ink-2);
    font-size: var(--t-label);
    margin-top: 6px;
  }
  summary {
    margin-top: 10px;
    min-height: 28px;
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  .kicker {
    margin-top: 10px;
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
  h2 {
    font-size: var(--t-lead);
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
    letter-spacing: -0.025em;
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
    width: calc(100% + 20px);
    margin-inline: -10px;
    padding: 4px 10px;
    border-radius: 14px;
    min-height: 44px;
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
  .donemsg {
    margin-right: auto;
    color: var(--ink-2);
    min-width: 0;
  }
</style>
