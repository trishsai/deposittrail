<script lang="ts">
  // The local investigator beside a record: what it checked, what it found, what it is unsure of,
  // and at most one change that only the owner can approve. Not a chat.
  import { call } from '../api/client';
  import type { Citation, Investigation, InvestigationSummary, RecordRef } from '../api/types';
  import { openDrill, openRef } from '../evidence/open';
  import { count, money, plural, stamp } from '../format';
  import { closeLayer, layers } from '../stage/layers.svelte';
  import { goto } from '../stage/navigate.svelte';
  import { app, changed } from '../state/app.svelte';
  import { query } from '../state/query.svelte';
  import { problem, say } from '../state/toast.svelte';
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';
  import SourceLinks from './SourceLinks.svelte';
  import { onDestroy, untrack } from 'svelte';

  let {
    context = null,
    first = '',
    earlier = null,
  }: {
    context?: RecordRef | null;
    /** A question to answer at once. */
    first?: string;
    /** An answer given before, to show again. */
    earlier?: number | null;
  } = $props();
  const business_id = app.business!.id;
  const uid = $props.id();
  const suggestions = query('suggested_questions', () => ({ business_id, context }));
  const past = query('investigation_list', () => ({ business_id }));
  const agent = query('agent_status', () => ({}));

  let question = $state(''),
    current = $state.raw<Investigation | null>(null),
    starting = $state(false),
    decided = $state<'approved' | 'declined' | null>(null),
    deciding = $state(false);
  let timer: ReturnType<typeof setTimeout>,
    turn = 0;
  onDestroy(() => {
    turn++;
    clearTimeout(timer);
  });
  // A different record starts clean. Derived, so a reload of the same record keeps the answer.
  const record = $derived(`${context?.kind}${context?.id}`);
  $effect(() => {
    void record;
    turn++;
    clearTimeout(timer);
    current = null;
    decided = null;
    if (earlier != null) void poll(earlier, turn);
    else if (first) untrack(() => void ask(first));
  });

  async function poll(id: number, mine: number) {
    try {
      const r = await call('investigation_get', { business_id, investigation_id: id });
      if (mine !== turn) return;
      current = r;
      if (r.status === 'running') timer = setTimeout(() => void poll(id, mine), 250);
      else changed();
    } catch (e) {
      if (mine === turn) problem(e);
    }
  }
  async function ask(q: string) {
    if (!q.trim() || starting) return;
    starting = true;
    decided = null;
    clearTimeout(timer);
    const mine = ++turn;
    try {
      const r = await call('investigation_start', { business_id, question: q.trim(), context });
      question = '';
      await poll(r.investigation_id, mine);
    } catch (e) {
      problem(e);
    } finally {
      starting = false;
    }
  }
  async function show(s: InvestigationSummary) {
    decided = null;
    clearTimeout(timer);
    await poll(s.id, ++turn);
  }
  async function cancel() {
    const job = current?.job_id;
    if (job == null) return;
    try {
      await call('job_cancel', { job_id: job });
    } catch (e) {
      problem(e);
    }
  }
  const again = () => {
    turn++;
    clearTimeout(timer);
    current = null;
    decided = null;
  };
  async function decide(approve: boolean) {
    const a = current?.proposed_action;
    if (!a || deciding) return;
    deciding = true;
    try {
      const p = await call('action_propose', { business_id, investigation_id: current!.id, op: a.op, args: a.args });
      await call('action_decide', { business_id, decision_id: p.decision.id, approve });
      decided = approve ? 'approved' : 'declined';
      changed();
      say(approve ? 'Change made and logged.' : 'Declined. Nothing changed.');
    } catch (e) {
      problem(e);
    } finally {
      deciding = false;
    }
  }
  /** What the proposed change will set, in words, from the change itself. */
  const changes = $derived.by(() => {
    const args = (current?.proposed_action?.args ?? {}) as Record<string, unknown>;
    return Object.entries(args)
      .filter(([k, v]) => ['note', 'until', 'classification', 'promised_on', 'learn'].includes(k) && v != null)
      .map(([k, v]) => ({
        label:
          {
            note: 'Note',
            until: 'Snooze until',
            classification: 'Mark as',
            promised_on: 'Promised for',
            learn: 'Remember this',
          }[k] ?? k,
        value: String(v),
      }));
  });
  const confidence = { high: 'Confirmed by records', medium: 'Likely', low: 'Possible' };
  const cite = (el: HTMLElement, c: Citation) => openRef(el, c.ref, c.label);
  const all = (el: HTMLElement, list: Citation[]) =>
    openDrill(
      el,
      { op: 'rows_query', args: { business_id, query: { set: 'records', refs: list.map((c) => c.ref) } } },
      'Records cited',
    );
  function toImport() {
    for (const l of layers.list) closeLayer(l.id);
    void goto('records');
  }
  const mine = $derived(
    (past.data ?? [])
      .filter((s) => (context ? s.context?.kind === context.kind && s.context.id === context.id : !s.context))
      .slice(0, 3),
  );
  const engine = (i: Investigation) =>
    i.status === 'running'
      ? 'Checking your records'
      : i.engine === 'model'
        ? `Explained by the local model ${i.model_name ?? ''}. Figures come from your records.`
        : 'Worked out by built-in rules. No AI model was used.';
</script>

<div class="inv" aria-busy={current?.status === 'running'}>
  <h2>Look into it</h2>
  {#if !current}
    {#if suggestions.data?.length}
      <ul class="suggest">
        {#each suggestions.data as s (s.question)}<li>
            <button class="press" disabled={starting} onclick={() => ask(s.question)}>
              {s.question}<Icon name="open" size={14} />
            </button>
          </li>{/each}
      </ul>
    {/if}
    <form
      onsubmit={(e) => {
        e.preventDefault();
        void ask(question);
      }}
    >
      <label class="vh" for="{uid}-q">Ask a question about your records</label>
      <input class="field" id="{uid}-q" bind:value={question} placeholder="Or type a question" autocomplete="off" />
      <Button size="s" type="submit" disabled={!question.trim()} busy={starting}>Ask</Button>
    </form>
    {#if agent.data}<p class="meta">
        {agent.data.engine === 'model'
          ? `A local model can word the answer: ${agent.data.selected_model ?? ''}.`
          : 'No local model is set up, so built-in rules do the work.'}
      </p>{/if}
    {#if suggestions.error}<p class="meta" role="alert">{suggestions.error.message}</p>{/if}
    {#if mine.length}
      <h3>Asked before</h3>
      <ul class="past">
        {#each mine as s (s.id)}<li>
            <button onclick={() => show(s)}>{s.question}<small>{stamp(s.started_at)}</small></button>
          </li>{/each}
      </ul>
    {/if}
  {:else}
    <p class="q">{current.question}</p>
    {#if current.status === 'running'}
      <Button size="s" onclick={cancel}>Stop</Button>
    {:else if current.status === 'canceled'}
      <p class="meta">Stopped. Nothing was changed.</p>
    {:else if current.status === 'failed'}
      <p role="alert">{current.answer ?? 'The investigation could not finish.'}</p>
    {:else}
      {#if current.answer}<p class={['answer', current.answer.length > 150 && 'long']}>
          {@render prose(current.answer)}
        </p>{/if}
      {const top = $derived(current.findings[0])}
      {#if top}<p class="fact">
          {#if top.amount}<b class="num">{money(top.amount)}</b>{/if}<span class="tag">
            {confidence[top.confidence]}
          </span>
        </p>{/if}
    {/if}
    <p class="meta" role="status">{engine(current)}</p>
    {#if current.status === 'completed'}
      {#if current.findings.length}
        <h3>Records relied on</h3>
        <ul class="findings">
          {#each current.findings as f, i (f.seq)}
            <li>
              <p>{@render prose(f.statement.replace(/^(Possible|Likely): /, ''))}</p>
              {#if i}<span class="tag">{confidence[f.confidence]}</span>
                {#if f.amount && !f.statement.includes(money(f.amount))}<b class="num">{money(f.amount)}</b>{/if}{/if}
              <span class="cites">
                {#each f.citations.slice(0, 2) as c (c.ref.kind + c.ref.id)}
                  <button class="cite" onclick={(e) => cite(e.currentTarget, c)}>{c.label}</button>
                  <SourceLinks sources={c.sources} max={1} />
                {/each}
                {#if f.citations.length > 2}<button class="cite" onclick={(e) => all(e.currentTarget, f.citations)}>
                    See these {count(f.citations.length)} records
                  </button>{/if}
              </span>
            </li>
          {/each}
        </ul>
      {/if}
      {#if current.missing_data.length || current.uncertainty.length}
        <h3>{current.missing_data.length ? 'What is missing' : 'What this rests on'}</h3>
        <ul class="plain">
          {#each [...current.missing_data, ...current.uncertainty] as m (m)}<li>{m}</li>{/each}
        </ul>
        {#if current.missing_data.length}<Button size="s" onclick={toImport}>Import records</Button>{/if}
      {/if}
      {#if current.proposed_action}
        {const a = $derived(current.proposed_action)}
        <div class="proposal">
          <h3>Suggested action</h3>
          <p><b>{a.label}</b></p>
          <p>{a.description}</p>
          {#if changes.length}<dl>
              {#each changes as c (c.label)}<dt>{c.label}</dt>
                <dd>{c.value}</dd>{/each}
            </dl>{/if}
          {#if decided}
            <p class="meta">{decided === 'approved' ? 'Approved and logged.' : 'Declined. Nothing changed.'}</p>
          {:else}
            <div class="btns">
              <Button size="s" tone="dark" busy={deciding} onclick={() => decide(true)}>Approve</Button>
              <Button size="s" disabled={deciding} onclick={() => decide(false)}>Decline</Button>
            </div>
          {/if}
        </div>
      {/if}
      {#if current.alternatives.length}
        <h3>Other explanations</h3>
        <ul class="plain">
          {#each current.alternatives as a (a.explanation)}<li><b>{a.explanation}</b><small>{a.why}</small></li>{/each}
        </ul>
      {/if}
    {/if}
    <details open={current.status === 'running'}>
      <summary>How this was worked out</summary>
      <ol class="steps">
        {#each current.steps as s (s.seq)}
          <li>
            <Icon name={s.kind === 'conclusion' ? 'check' : s.kind === 'check' ? 'sliders' : 'records'} size={14} />
            <span>
              <b>{s.title}</b>{#if s.result_summary || s.detail}<small>
                  {s.result_summary ? s.result_summary.replace(/ from v_\w+$/, ' checked') : s.detail}
                </small>{/if}
            </span>
          </li>
        {/each}
      </ol>
    </details>
    {#if current.status !== 'running'}<Button size="s" onclick={again}>Ask something else</Button>{/if}
  {/if}
</div>

<!-- A minus or a bill number stays on one line. -->
{#snippet prose(text: string)}
  {#each text.split(/(\S*[-−]\S*)/) as part, i (i)}{#if i % 2 && part.length < 24}<span class="nw">
        {part}
      </span>{:else}{part}{/if}{/each}
{/snippet}

<style>
  .nw {
    white-space: nowrap;
  }
  .inv {
    display: grid;
    gap: 9px;
    justify-items: start;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  h2 {
    font-size: var(--t-lead);
    font-weight: 600;
    letter-spacing: -0.02em;
  }
  h3 {
    font-size: var(--t-label);
    font-weight: 600;
    margin-top: 6px;
  }
  .suggest {
    display: grid;
    gap: 5px;
    width: 100%;
  }
  .suggest button {
    width: 100%;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    min-height: 36px;
    padding: 7px 14px;
    border-radius: 18px;
    background: var(--pearl);
    color: var(--on-pearl);
    font-size: var(--t-label);
    line-height: 1.3;
  }
  .suggest :global(svg) {
    flex: none;
  }
  form {
    display: flex;
    gap: 6px;
    width: 100%;
  }
  input {
    flex: 1;
  }
  .meta {
    color: var(--ink-3);
    font-size: var(--t-micro);
    line-height: 1.4;
  }
  .past,
  .steps,
  .findings,
  .plain {
    display: grid;
    gap: 7px;
    width: 100%;
  }
  .past button {
    display: grid;
    font-size: var(--t-label);
    text-align: left;
  }
  small {
    display: block;
    color: var(--ink-3);
    font-size: var(--t-micro);
    line-height: 1.4;
  }
  .q {
    font-weight: 560;
  }
  .steps li {
    display: flex;
    gap: 8px;
    font-size: var(--t-label);
    animation: in var(--d-move) var(--arrive) both;
  }
  .steps b {
    font-weight: 560;
    display: block;
    line-height: 1.3;
  }
  .steps :global(svg) {
    margin-top: 1px;
    color: var(--ink-3);
  }
  @keyframes in {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }
  .answer {
    font-size: var(--answer, 1.125rem);
    font-weight: 600;
    letter-spacing: -0.022em;
    line-height: 1.25;
    user-select: text;
    -webkit-user-select: text;
  }
  /* A few sentences are for reading, not for shouting. */
  .answer.long {
    max-width: 68ch;
    font-size: var(--t-lead);
    font-weight: 500;
    letter-spacing: -0.011em;
    line-height: 1.5;
    text-wrap: pretty;
  }
  .fact {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 10px;
  }
  .fact b {
    font-size: var(--t-figure);
    font-weight: 600;
    letter-spacing: -0.025em;
  }
  details {
    width: 100%;
  }
  summary {
    min-height: 28px;
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  details ol {
    margin-top: 6px;
  }
  .findings li {
    display: grid;
    gap: 3px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--line);
    font-size: var(--t-label);
  }
  .tag {
    font-size: var(--t-micro);
    color: var(--ink-3);
    font-weight: 600;
  }
  .findings b {
    font-weight: 600;
  }
  .cites {
    display: flex;
    flex-wrap: wrap;
    gap: 3px 10px;
    align-items: baseline;
  }
  .cite {
    font-size: var(--t-micro);
    font-weight: 560;
    text-align: left;
    padding: 3px 10px;
    border-radius: 14px;
    background: var(--pearl);
    color: var(--on-pearl);
  }
  .plain li {
    font-size: var(--t-label);
    line-height: 1.38;
  }
  .plain b {
    display: block;
    font-weight: 560;
  }
  .proposal {
    width: 100%;
    padding: 13px 14px;
    border-radius: 22px;
    background: var(--sheet-2);
    display: grid;
    gap: 6px;
    font-size: var(--t-label);
  }
  .proposal h3 {
    margin: 0;
  }
  dl {
    margin: 0;
    display: grid;
    gap: 2px;
  }
  dt {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  dd {
    margin: 0;
  }
  .btns {
    display: flex;
    gap: 6px;
  }
</style>
