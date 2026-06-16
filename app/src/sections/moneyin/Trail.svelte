<script lang="ts">
  // The full route of one amount: what was opened, exact arithmetic, what happened when, and the decision.
  import { call } from '../../lib/api/client';
  import type { RecordRef } from '../../lib/api/types';
  import Sources from '../../lib/evidence/Sources.svelte';
  import { openRef } from '../../lib/evidence/open';
  import { day, money, stamp } from '../../lib/format';
  import { app, changed } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Icon from '../../lib/ui/Icon.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import State from '../../lib/ui/State.svelte';
  import { broken, stageLook } from '../../lib/ui/route';

  let { ref }: { ref: RecordRef; close: () => void } = $props();
  const business_id = app.business!.id;
  const q = query('route_get', () => ({ business_id, ref }));
  const d = $derived(q.data);
  let busy = $state(false);

  const gap = $derived(d?.route.links.find(broken));
  const statement = $derived.by(() => {
    if (!d) return '';
    const last = d.route.stages.at(-1),
      before = d.route.stages.at(-2);
    if (!d.bank_amount && before?.amount)
      return `${before.title === 'Payout' ? (d.route.stages[1]?.title ?? 'The processor') : before.title} sent ${money(before.amount)}. ${last?.state === 'in_transit' ? 'It has not reached the bank yet.' : 'The bank has no record of it.'}`;
    if (d.unexplained.minor)
      return `${money(d.bank_amount ?? d.route.amount)} reached the bank. ${money({ ...d.unexplained, minor: Math.abs(d.unexplained.minor) })} of it is not explained.`;
    return `${money(d.bank_amount ?? d.route.amount)} reached the bank and every dollar is explained.`;
  });

  async function decide(op: 'match_approve' | 'match_reject', id: number, done: string) {
    busy = true;
    try {
      const r = await call(op, { business_id, match_group_id: id });
      changed();
      say(done, {
        undo: async () => {
          try {
            await call('decision_undo', { business_id, decision_id: r.decision.id });
            changed();
          } catch (e) {
            problem(e);
          }
        },
      });
    } catch (e) {
      problem(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if d}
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
              <span class="mat {stageLook[s.stage].mat}"></span><span class="t">
                {s.title} <em>{s.date ? (s.amount ? '' : 'Due ') + day(s.date) : ''}</em>
              </span><Icon name={stageLook[s.stage].icon} size={18} />
              <b class="num">{s.amount ? money(s.amount) : 'No record'}</b>
            </li>
            {#if i < d.route.links.length}<i class={{ cut: broken(d.route.links[i]) }}>
                {#if broken(d.route.links[i])}<Icon name="gap" size={20} w={2} />{/if}
              </i>{/if}
          {/each}
        </ol>
      </Panel>
      <div class="sum">
        <h2>How the amount adds up</h2>
        <table>
          <tbody>
            {#each d.lines.filter((l) => l.kind !== 'unexplained') as l, i (i)}
              <tr>
                <th scope="row">
                  {#if l.ref}{const target = $derived(l.ref)}<button
                      class="lk"
                      onclick={(e) => openRef(e.currentTarget.closest('tr'), target, l.label)}
                    >
                      {l.label}
                    </button>{:else}{l.label}{/if}
                </th>
                <td><Sources sources={l.sources} /></td>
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
        {#if d.reasons.length}<h2 class="why">Why these belong together</h2>
          <ul class="reasons">
            {#each d.reasons as r (r.code)}<li>
                <Icon name={r.weight_ppm < 0 ? 'x' : 'check'} size={15} w={2} />{r.text}
              </li>{/each}
          </ul>{/if}
      </div>
    </section>

    <aside>
      <Panel class="side" r={36} fill="var(--well)" edge="none">
        <h2>What happened when</h2>
        <ol class="time">
          {#each d.timeline as t, i (i)}<li class={t.state}>
              <span class="dot"></span><b>{t.at ? stamp(t.at) : day(t.date)}</b><span>{t.label}</span>
            </li>{/each}
        </ol>
      </Panel>
      {#if d.missing_links.length}
        <Panel class="side ask" r={36} fill="var(--well-2)" edge="none">
          <h2>What is missing</h2>
          {#each d.missing_links as m (m.stage)}<p>
              {m.message}{m.needs_import ? ` Import ${m.needs_import} to close this gap.` : ''}
            </p>{/each}
        </Panel>
      {/if}
    </aside>

    <footer>
      <span class="state"><State state={d.route.state} /></span>
      {#if d.status === 'proposed' && d.match_group_id}
        {const id = $derived(d.match_group_id)}
        <Button
          disabled={busy}
          onclick={() => decide('match_reject', id, 'Match rejected. It will not be suggested again.')}
        >
          Not a match
        </Button>
        <Button tone="dark" {busy} onclick={() => decide('match_approve', id, 'Match confirmed.')}>
          Confirm match
        </Button>
      {/if}
    </footer>
  </div>
{:else if q.error}<p class="fail" role="alert">{q.error.message}</p>{/if}

<style>
  .trail {
    height: 100%;
    display: grid;
    grid-template: minmax(0, 1fr) auto / minmax(0, 1fr) 330px;
    gap: 0 14px;
    padding: 12px 14px 20px 12px;
    color: var(--ink);
  }
  .main {
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 20px;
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
    height: 118px;
    border-radius: 22px;
    padding: 14px 15px;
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
  .t {
    font: 360 0.9375rem/1.2 var(--serif);
    padding-right: 24px;
    display: block;
  }
  .t em {
    font-style: normal;
    opacity: 0.55;
  }
  .route li > :global(svg) {
    position: absolute;
    right: 13px;
    top: 12px;
  }
  .route b {
    position: absolute;
    left: 15px;
    bottom: 13px;
    font-size: 1.1875rem;
    font-weight: 600;
    letter-spacing: -0.028em;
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
  .sum {
    padding: 0 12px 0 30px;
    min-height: 0;
    overflow: auto;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    margin-top: 8px;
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
    width: 34%;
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
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto;
    gap: 14px;
    padding-top: 58px;
    min-height: 0;
  }
  .trail :global(.side) {
    padding: 22px;
    min-height: 0;
    overflow: auto;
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
    align-items: center;
    gap: 7px;
    padding: 16px 8px 0 28px;
    min-height: 56px;
  }
  .state {
    margin-right: auto;
  }
  .fail {
    padding: 40px;
    color: var(--ink-2);
  }
</style>
