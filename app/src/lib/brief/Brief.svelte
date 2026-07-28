<script lang="ts">
  // A short letter: how fresh the records are, where things stand, what to do today.
  // Every sentence opens the rows it was worked out from.
  import type { BriefFact } from '../api/types';
  import { openDrill } from '../evidence/open';
  import { day, plural, stamp } from '../format';
  import { app } from '../state/app.svelte';
  import { query } from '../state/query.svelte';
  import { problem, say } from '../state/toast.svelte';
  import Button from '../ui/Button.svelte';

  // The rule-worded letter comes first; a model's wording replaces it if one answers.
  const ask = (use_model: boolean) => () => (app.business ? { business_id: app.business.id, use_model } : null);
  const q = query('brief_get', ask(false));
  const worded = query('brief_get', ask(true));
  const b = $derived(worded.data?.ai_text ? worded.data : q.data);
  const fresh = $derived.by(() => {
    if (!b) return '';
    const f = b.freshness;
    if (!f.bank_through) return 'No bank records have been imported yet, so this brief is incomplete.';
    const old = f.stale_days ? `, ${plural(f.stale_days, 'day')} before ${day(b.as_of)}` : '';
    const last = f.last_import_at ? ` The last import was ${stamp(f.last_import_at)}.` : '';
    return `Bank records run through ${day(f.bank_through, b.as_of)}${old}.${last}`;
  });
  const standing = $derived(b?.facts.filter((f) => f.code !== 'priority') ?? []);
  const today = $derived(b?.facts.filter((f) => f.code === 'priority') ?? []);
  const asText = $derived(
    b
      ? [
          `Morning brief, ${app.business?.name}, ${day(b.as_of)}`,
          fresh,
          b.ai_text ?? standing.map((f) => f.text).join(' '),
          today.length ? 'To do today:\n' + today.map((f) => '- ' + f.text).join('\n') : '',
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
  const open = (el: HTMLElement, f: BriefFact) => {
    if (f.drill) void openDrill(el, f.drill, f.text.slice(0, 80));
  };
</script>

{#snippet sentence(f: BriefFact)}
  <!-- A span, not a button: a sentence has to wrap inside its paragraph. -->
  {#if f.drill}<span
      class="s door"
      role="button"
      tabindex="0"
      onclick={(e) => open(e.currentTarget, f)}
      onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && (e.preventDefault(), open(e.currentTarget, f))}
    >
      {f.text}
    </span>{:else}<span class="s">{f.text}</span>{/if}
{/snippet}

<article>
  <header>
    <h1>Morning brief</h1>
    <p>{b ? day(b.as_of) : ''} · {app.business?.name}</p>
  </header>
  {#if q.error}
    <p role="alert">{q.error.message}</p>
  {:else if !b}
    <p class="fresh" role="status">Adding up this morning's figures</p>
  {:else if b}
    <p class="fresh">{fresh}</p>
    {#if b.ai_text}
      <p class="letter">{b.ai_text}</p>
      <p class="quiet">Worded by a model running on this computer{b.ai_model ? `, ${b.ai_model}` : ''}.</p>
      <h2>The figures behind it</h2>
    {/if}
    <div class="letter">
      {#each standing as f (f.code)}<p>{@render sentence(f)}</p>{/each}
    </div>
    {#if !standing.length}<p>There is nothing to report yet. Import a bank statement to get a brief.</p>{/if}
    <h2>What to do today</h2>
    {#if today.length}
      <ol>
        {#each today as f, i (i)}<li>{@render sentence(f)}</li>{/each}
      </ol>
    {:else}<p>Nothing needs a decision today.</p>{/if}
    <footer><Button tone="dark" onclick={copy}>Copy as text</Button></footer>
  {/if}
</article>

<style>
  article {
    height: 100%;
    overflow: auto;
    padding: 44px max(32px, calc(50% - 340px)) 36px;
    user-select: text;
    -webkit-user-select: text;
  }
  h1 {
    font-size: 2.25rem;
    font-weight: 600;
    letter-spacing: -0.036em;
    line-height: 1.1;
  }
  header p,
  .quiet {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .fresh {
    margin-top: 20px;
    color: var(--ink-2);
  }
  .letter {
    margin-top: 16px;
    font-size: 1.1875rem;
    line-height: 1.6;
    letter-spacing: -0.012em;
  }
  h2 {
    font-size: 1.125rem;
    font-weight: 600;
    letter-spacing: -0.02em;
    margin-top: 28px;
  }
  .letter p + p {
    margin-top: 10px;
  }
  /* A quiet mark says the sentence opens; the underline arrives with the pointer or the keyboard. */
  .door {
    cursor: default;
    border-radius: 4px;
    text-underline-offset: 4px;
    text-decoration-thickness: 1px;
    box-decoration-break: clone;
    -webkit-box-decoration-break: clone;
  }
  .door::after {
    content: '\00a0↗';
    font-size: 0.75em;
    color: var(--ink-3);
  }
  .door:hover,
  .door:focus-visible {
    text-decoration: underline;
    background: var(--sheet-2);
  }
  ol {
    margin-top: 10px;
    display: grid;
    gap: 10px;
    list-style: decimal;
    padding-left: 20px;
    font-size: var(--t-lead);
    line-height: 1.5;
  }
  footer {
    margin-top: 28px;
  }
</style>
