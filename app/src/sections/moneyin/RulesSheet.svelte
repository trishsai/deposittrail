<script lang="ts">
  // Rules learned from the owner's decisions: what each does, where it came from, edit, turn off.
  import { call } from '../../lib/api/client';
  import type { MatchRule } from '../../lib/api/types';
  import { day, money, plural } from '../../lib/format';
  import { app, changed } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import { openRef } from '../../lib/evidence/open';
  let { close: _ }: { close: () => void } = $props();

  const business_id = app.business!.id;
  const q = query('match_rules_list', () => ({ business_id }));
  // With no rules yet, the way to make one is to confirm a suggestion.
  const suggestion = query('routes_list', () =>
    q.data && !q.data.length ? { business_id, state: 'uncertain', page: { limit: 1 } } : null,
  );
  const first = $derived(suggestion.data?.rows[0]?.route);
  const none = $derived(!!q.data && !q.data.length);
  type Criteria = Record<string, unknown>;
  let editing = $state<number | null>(null),
    name = $state(''),
    text = $state(''),
    why = $state(''),
    busy = $state(false);

  const criteria = (r: MatchRule) => (r.criteria ?? {}) as Criteria;
  const learned = (r: MatchRule) =>
    r.learned_from
      ? `Learned from your decision on ${day((r.learned_from.decided_at ?? r.learned_from.created_at).slice(0, 10), app.business?.as_of_date ?? undefined)}`
      : `Added ${day(r.created_at.slice(0, 10))}`;
  function edit(r: MatchRule) {
    editing = r.id;
    name = r.name;
    text = String(criteria(r).payer_text ?? '');
    why = String(criteria(r).why ?? '');
  }
  async function save(r: MatchRule) {
    busy = true;
    try {
      const next = { ...criteria(r) };
      if ('payer_text' in next) next.payer_text = text.trim();
      if ('why' in next) next.why = why.trim();
      await call('match_rules_update', { business_id, rule_id: r.id, name: name.trim(), criteria: next });
      changed();
      editing = null;
      say('Rule saved. It applies the next time records are matched.');
    } catch (e) {
      problem(e);
    } finally {
      busy = false;
    }
  }
  async function toggle(r: MatchRule, disabled: boolean) {
    try {
      await call('match_rules_disable', { business_id, rule_id: r.id, disabled });
      changed();
      say(disabled ? 'Rule turned off.' : 'Rule turned on.', {
        undo: async () => {
          await call('match_rules_disable', { business_id, rule_id: r.id, disabled: !disabled }).catch(problem);
          changed();
        },
      });
    } catch (e) {
      problem(e);
    }
  }
</script>

<SheetFrame
  size={none ? 'small' : 'medium'}
  ready={!!q.data || !!q.error}
  title="Matching rules"
  sub={none
    ? 'No rules yet. Confirm a suggested match and choose "Remember this" to make one.'
    : 'Rules only suggest or explain. They come from decisions you approve, and you can change or turn them off.'}
>
  <div class="list">
    {#if q.error}<p class="note" role="alert">{q.error.message}</p>{/if}
    {#each q.data ?? [] as r (r.id)}
      <article class={['well', !r.enabled && 'off']}>
        <header>
          <h2>{r.name}</h2>
          <span class="tag">{r.enabled ? 'On' : 'Off'}</span>
        </header>
        <p>{r.description}</p>
        <p class="meta">{learned(r)}, used {plural(r.times_applied, 'time')}.</p>
        {#if editing === r.id}
          <form
            onsubmit={(e) => {
              e.preventDefault();
              void save(r);
            }}
          >
            <label class="field">Name<input autocomplete="off" bind:value={name} required /></label>
            {#if 'payer_text' in criteria(r)}<label class="field">
                Bank wording to look for<input autocomplete="off" bind:value={text} required minlength="4" />
              </label>{/if}
            {#if 'why' in criteria(r)}<label class="field">
                Why this difference is acceptable<input autocomplete="off" bind:value={why} required />
              </label>
              <p class="meta">
                Largest difference: {money({
                  minor: Number(criteria(r).max_difference_minor ?? 0),
                  currency: app.business!.currency,
                })}
              </p>{/if}
            <div class="btns">
              <Button size="s" tone="dark" type="submit" {busy}>Save rule</Button>
              <Button size="s" onclick={() => (editing = null)}>Cancel</Button>
            </div>
          </form>
        {:else}
          <details>
            <summary>
              {r.preview_count
                ? `Would read ${plural(r.preview_count, 'unmatched bank line')}`
                : 'Reads no unmatched bank lines right now'}
            </summary>
            <ul>
              {#each r.preview as line (line)}<li>{line}</li>{/each}
            </ul>
          </details>
          <div class="btns">
            <Button size="s" onclick={() => edit(r)}>Edit</Button>
            <Button size="s" onclick={() => toggle(r, r.enabled)}>{r.enabled ? 'Turn off' : 'Turn on'}</Button>
          </div>
        {/if}
      </article>
    {/each}
  </div>
  {#snippet footer()}
    {#if none && first}
      <Button tone="dark" onclick={(e) => openRef(e.currentTarget, first.ref, first.title)}>
        Review a suggested match
      </Button>
    {/if}
  {/snippet}
</SheetFrame>

<style>
  .list {
    display: grid;
    gap: 10px;
  }
  article {
    display: grid;
    gap: 7px;
    justify-items: start;
  }
  article + article {
    margin-top: 0;
  }
  header {
    display: flex;
    gap: 10px;
    align-items: center;
  }
  h2 {
    overflow-wrap: anywhere;
  }
  header h2 {
    margin: 0;
  }
  .tag {
    font-size: var(--t-micro);
    font-weight: 600;
    padding: 2px 10px;
    border-radius: 99px;
    background: var(--pearl);
    color: var(--on-pearl);
  }
  .off h2,
  .off > p {
    color: var(--ink-3);
  }
  .meta {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  summary {
    min-height: 28px;
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  ul {
    margin-top: 6px;
    display: grid;
    gap: 3px;
    font-size: var(--t-label);
    color: var(--ink-3);
    overflow-wrap: anywhere;
  }
  form {
    display: grid;
    gap: 9px;
    width: min(100%, 460px);
  }
  .btns {
    display: flex;
    gap: 7px;
    margin-top: 4px;
  }
</style>
