<script lang="ts">
  // Rules learned from the owner's decisions: what each does, where it came from, edit, turn off.
  import { call } from '../../lib/api/client';
  import type { MatchRule } from '../../lib/api/types';
  import { day, money, plural } from '../../lib/format';
  import { app, changed } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  let { close: _ }: { close: () => void } = $props();

  const business_id = app.business!.id;
  const q = query('match_rules_list', () => ({ business_id }));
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

<div class="rs">
  <Panel class="lead" r={40} fill="var(--satin)" edge="var(--ring-soft)">
    <h1>Matching rules</h1>
    <p>
      Rules only suggest or explain. They are made from decisions you approve, and you can change or turn them off here.
    </p>
  </Panel>
  <div class="list">
    {#if q.error}<p class="note" role="alert">{q.error.message}</p>
    {:else if q.data && !q.data.length}
      <p class="note">
        No rules yet. When you confirm a suggested match, choose "Remember this" and the wording is learned.
      </p>
    {/if}
    {#each q.data ?? [] as r (r.id)}
      <article class={{ off: !r.enabled }}>
        <header>
          <h2>{r.name}</h2>
          <span class="tag">{r.enabled ? 'On' : 'Off'}</span>
        </header>
        <p>{r.description}</p>
        <p class="meta">{learned(r)} · used {plural(r.times_applied, 'time')}</p>
        {#if editing === r.id}
          <form
            onsubmit={(e) => {
              e.preventDefault();
              void save(r);
            }}
          >
            <label>Name<input bind:value={name} required /></label>
            {#if 'payer_text' in criteria(r)}<label>
                Bank wording to look for<input bind:value={text} required minlength="4" />
              </label>{/if}
            {#if 'why' in criteria(r)}<label>
                Why this difference is acceptable<input bind:value={why} required />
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
</div>

<style>
  .rs {
    height: 100%;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    gap: 14px;
    padding: 12px 14px 14px 12px;
  }
  .rs :global(.lead) {
    padding: 26px 84px 24px 30px;
  }
  h1 {
    font-size: 1.875rem;
    font-weight: 600;
    letter-spacing: -0.033em;
    line-height: 1.1;
  }
  .rs :global(.lead p) {
    color: var(--ink-2);
    margin-top: 8px;
    max-width: 62ch;
  }
  .list {
    overflow: auto;
    padding: 0 16px 8px;
    display: grid;
    align-content: start;
    gap: 10px;
  }
  article {
    background: var(--sheet-2);
    border-radius: 24px;
    padding: 18px 20px;
    display: grid;
    gap: 7px;
    justify-items: start;
  }
  header {
    display: flex;
    gap: 10px;
    align-items: center;
  }
  h2 {
    font-size: 1.0625rem;
    font-weight: 600;
    letter-spacing: -0.02em;
    overflow-wrap: anywhere;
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
  label {
    display: grid;
    gap: 4px;
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  input {
    height: 36px;
    border-radius: 14px;
    border: 0;
    background: var(--pearl);
    color: var(--on-pearl);
    padding: 0 12px;
    box-shadow: inset 0 0 0 1px var(--line);
    user-select: text;
    -webkit-user-select: text;
  }
  .btns {
    display: flex;
    gap: 7px;
    margin-top: 4px;
  }
  .note {
    color: var(--ink-2);
    padding: 8px 14px;
  }
</style>
