<script lang="ts">
  // One page, read with coffee: the one thing that matters today, four figures, and at most five
  // things to do. Every figure comes from the engine and opens the rows behind it.
  import type { Drill, ExceptionSummary } from '../api/types';
  import { openDrill, openRef } from '../evidence/open';
  import { day, money, monthName, plural, stamp, weekday, words } from '../format';
  import { kinds } from '../../sections/moneyin/cases';
  import { sheetShape } from '../stage/layers.svelte';
  import { app } from '../state/app.svelte';
  import { query } from '../state/query.svelte';
  import { problem, say } from '../state/toast.svelte';
  import Button from '../ui/Button.svelte';
  import { edges } from '../design/edges';

  const q = query('brief_get', () => (app.business ? { business_id: app.business.id } : null));
  const b = $derived(q.data);
  // A model on this computer writes the brief out only when asked: it can take a minute.
  const agent = query('agent_status', () => ({}));
  const model = $derived(agent.data?.engine === 'model' ? agent.data.selected_model : null);
  let asked = $state(false);
  const worded = query('brief_get', () =>
    asked && app.business ? { business_id: app.business.id, use_model: true } : null,
  );
  const dash = query('dashboard_get', () => (app.business ? { business_id: app.business.id } : null));
  const queue = query('exceptions_list', () =>
    app.business ? { business_id: app.business.id, status: 'open', page: { limit: 5 } } : null,
  );
  const ready = $derived(!!dash.data && !!queue.data);
  sheetShape(() => ({ size: 'medium', ready: ready || !!q.error || !!dash.error, fill: false }));

  const asOf = $derived(dash.data?.as_of ?? '');
  const date = $derived(asOf ? `${weekday(asOf)}, ${monthName(asOf)} ${+asOf.slice(8, 10)}` : '');
  const figures = $derived.by(() => {
    const d = dash.data;
    if (!d) return [];
    const of = <T extends { drill: Drill }>(label: string, a: { state: string; data?: T }, pick: (t: T) => string) =>
      a.state === 'ok' && a.data ? [{ label, value: pick(a.data), drill: a.data.drill }] : [];
    return [
      ...of('In the bank', d.cash_available, (x) => money(x.amount)),
      ...of('Coming in', d.coming_in, (x) => money(x.amount)),
      ...of('Due in 14 days', d.due_soon, (x) => money(x.amount)),
      ...of('Unexplained', d.unexplained, (x) => money(x.amount)),
    ];
  });
  const actions = $derived(queue.data?.rows.slice(0, 5) ?? []);
  function deadline(e: ExceptionSummary) {
    if (!e.due_date) return 'No deadline';
    if (e.due_date === asOf) return 'Due today';
    return `${e.due_date < asOf ? 'Was due' : 'Due'} ${day(e.due_date, asOf)}`;
  }
  const fresh = $derived.by(() => {
    if (!b) return '';
    const f = b.freshness;
    if (!f.bank_through) return 'No bank records have been imported yet, so this brief is incomplete.';
    const old = f.stale_days ? `, ${plural(f.stale_days, 'day')} before ${day(b.as_of)}` : '';
    const last = f.last_import_at ? ` The last import was ${stamp(f.last_import_at)}.` : '';
    return `Bank records run through ${day(f.bank_through, b.as_of)}${old}.${last}`;
  });
  const shown = ['cash_available', 'coming_in', 'due_soon', 'unexplained', 'priority'];
  const rest = $derived(b?.facts.filter((f) => !shown.includes(f.code)) ?? []);
  const asText = $derived(
    ready
      ? [
          `Morning brief, ${app.business?.name}, ${date}`,
          dash.data?.headline.text ?? '',
          worded.data?.ai_text ?? '',
          figures.map((f) => `${f.label}: ${f.value}`).join('\n'),
          actions.length
            ? 'What to do today:\n' +
              actions
                .map((e, i) => {
                  const amount = e.cash_impact ? `, ${money(e.cash_impact)}` : '';
                  return `${i + 1}. ${words(e.title, asOf)}${amount}, ${deadline(e).toLowerCase()}`;
                })
                .join('\n')
            : 'Nothing needs a decision today.',
          ...rest.map((f) => words(f.text, asOf)),
          fresh,
        ]
          .filter(Boolean)
          .join('\n\n')
      : '',
  );
  async function copy() {
    try {
      await navigator.clipboard.writeText(asText);
      say('Brief copied.');
    } catch {
      problem(new Error('The brief could not be copied. Select the text and copy it instead.'));
    }
  }
</script>

<article class="brief" {@attach edges}>
  <header>
    <p class="date">{date}</p>
    <p class="who">Morning brief for {app.business?.name}</p>
  </header>
  {#if q.error || dash.error}
    <p role="alert">{(q.error ?? dash.error)!.message}</p>
  {:else if !ready}
    <p class="wait" role="status">Adding up this morning's figures</p>
  {:else if dash.data}
    <h1>
      <button class="door hov" onclick={(e) => openDrill(e.currentTarget, dash.data!.headline.drill, 'Today')}>
        {words(dash.data.headline.text, asOf)}
      </button>
    </h1>
    <ul class="figs">
      {#each figures as f (f.label)}
        <li>
          <button class="hov" onclick={(e) => openDrill(e.currentTarget, f.drill, f.label)}>
            <span>{f.label}</span><b class="num">{f.value}</b>
          </button>
        </li>
      {/each}
    </ul>
    <section class="well">
      <h2>What to do today</h2>
      {#if actions.length}
        <ol>
          {#each actions as e, i (e.id)}
            <li>
              <i class="num" aria-hidden="true">{i + 1}</i>
              <span class="what">
                <b>{words(e.title, asOf)}</b>
                <small>{kinds[e.kind].label}. {deadline(e)}.</small>
              </span>
              <span class="amt num">{e.cash_impact ? money(e.cash_impact) : ''}</span>
              <Button size="s" onclick={(ev) => openRef(ev.currentTarget, e.ref, e.title)}>Review</Button>
            </li>
          {/each}
        </ol>
      {:else}<p>Nothing needs a decision today.</p>{/if}
    </section>
    {#if model || worded.data?.ai_text}
      <section class="well prose" aria-live="polite">
        <h2>In a few sentences</h2>
        {#if worded.data?.ai_text}
          <p>{worded.data.ai_text}</p>
          <p class="quiet">
            Written by {worded.data.ai_model ?? 'a model'} on this computer. Each sentence was checked against the figures
            here.
          </p>
        {:else if asked && !worded.settled}
          <p class="quiet">Writing on this computer. This can take up to a minute.</p>
        {:else if asked}
          <p>{worded.data?.ai_note ?? worded.error?.message}</p>
        {:else}
          <Button size="s" onclick={() => (asked = true)}>Write it out</Button>
        {/if}
      </section>
    {/if}
    <details>
      <summary>More</summary>
      {#each rest as f (f.code)}
        <p>
          {words(f.text, asOf)}
          {#if f.drill}<button class="lk" onclick={(e) => openDrill(e.currentTarget, f.drill!, 'Records')}>
              Show records
            </button>{/if}
        </p>
      {/each}
      <p class="quiet">{fresh}</p>
    </details>
    <footer>
      <Button onclick={() => print()}>Print</Button>
      <Button tone="dark" onclick={copy}>Copy as text</Button>
    </footer>
  {/if}
</article>

<style>
  article {
    max-height: var(--sheet-max, 100%);
    min-height: var(--sheet-min, 0);
    overflow: auto;
    padding: 36px 34px 24px;
    user-select: text;
    -webkit-user-select: text;
  }
  header {
    padding-right: 48px;
  }
  .date {
    font: 360 var(--t-figure)/1.2 var(--serif);
  }
  .who,
  .quiet {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .wait {
    min-height: 420px;
    margin-top: 24px;
    color: var(--ink-2);
  }
  h1 {
    margin-top: 22px;
    font-size: var(--t-big);
    font-weight: 600;
    letter-spacing: -0.025em;
    line-height: 1.12;
    text-wrap: balance;
  }
  .door {
    text-align: left;
    font: inherit;
    letter-spacing: inherit;
    border-radius: 12px;
  }
  .figs {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    margin: 22px -12px 20px;
  }
  .figs li + li {
    box-shadow: inset 1px 0 0 var(--line);
  }
  .figs button {
    display: grid;
    width: 100%;
    padding: 8px 12px;
    text-align: left;
    border-radius: 16px;
  }
  .figs span {
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  .figs b {
    font-size: var(--t-figure);
    font-weight: 600;
    letter-spacing: -0.025em;
  }
  h2 {
    font-size: var(--t-lead);
    font-weight: 600;
    letter-spacing: -0.02em;
    margin-bottom: 6px;
  }
  ol li {
    display: grid;
    grid-template-columns: 20px minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 12px;
    padding: 10px 0;
  }
  ol li + li {
    box-shadow: inset 0 1px 0 var(--line);
  }
  i {
    font-style: normal;
    color: var(--ink-3);
  }
  .what {
    display: grid;
    min-width: 0;
    line-height: 1.3;
  }
  .what b {
    font-weight: 560;
  }
  small {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .amt {
    font-weight: 600;
    white-space: nowrap;
    text-align: right;
  }
  .prose {
    display: grid;
    justify-items: start;
    gap: 6px;
    margin-top: 10px;
  }
  .prose p {
    max-width: 62ch;
    text-wrap: pretty;
  }
  details {
    margin: 14px 6px 0;
  }
  summary {
    min-height: 32px;
    color: var(--ink-2);
    font-size: var(--t-label);
  }
  details p {
    margin-top: 8px;
    color: var(--ink-2);
    max-width: 68ch;
  }
  .lk {
    text-decoration: underline;
    text-decoration-color: var(--ink-faint);
    text-underline-offset: 3px;
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 16px;
  }
  @media (max-width: 700px) {
    .figs {
      grid-template-columns: 1fr 1fr;
    }
  }
  /* One page on paper: only the brief, in ink on white. */
  @media print {
    :global(body *) {
      visibility: hidden;
    }
    :global(.sheetbox:has(.brief)),
    :global(.sheetbox:has(.brief) .sheet) {
      position: static !important;
      height: auto !important;
      width: auto !important;
      overflow: visible !important;
    }
    .brief,
    .brief * {
      visibility: visible;
    }
    .brief {
      position: fixed;
      inset: 0;
      max-height: none;
      color: #000;
      background: #fff;
    }
    footer,
    details > summary,
    .brief :global(button.lk) {
      display: none;
    }
  }
</style>
