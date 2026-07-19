<script lang="ts">
  // Saved column layouts. A file with the same headings is recognised and says so.
  import './forms.css';
  import { call } from '../api/client';
  import type { ImportTemplate } from '../api/types';
  import { query } from '../state/query.svelte';
  import { app, changed } from '../state/app.svelte';
  import { problem, say } from '../state/toast.svelte';
  import Button from '../ui/Button.svelte';
  import Panel from '../ui/Panel.svelte';
  import { breakable, kinds, fieldName } from './labels';

  let { template }: { template?: number } = $props();
  const q = query('template_list', () => (app.business ? { business_id: app.business.id } : null));
  let openId = $state<number | null>(null),
    name = $state(''),
    removing = $state(false);
  $effect(() => {
    const t = q.data?.find((x) => x.id === (openId ?? template)) ?? q.data?.[0];
    if (t && openId !== t.id) {
      openId = t.id;
      name = t.name;
      removing = false;
    }
  });
  const chosen = $derived(q.data?.find((t) => t.id === openId) ?? null);
  const pick = (t: ImportTemplate) => ((openId = t.id), (name = t.name), (removing = false));

  async function rename() {
    const business = app.business?.id,
      t = chosen;
    if (!business || !t || !name.trim()) return;
    try {
      await call('template_save', {
        business_id: business,
        template: {
          id: t.id,
          name: name.trim(),
          source_kind: t.source_kind,
          header_signature: t.header_signature,
          mapping: t.mapping,
          options: t.options,
        },
      });
      changed();
      say('Template renamed.');
    } catch (e) {
      problem(e);
    }
  }
  async function remove() {
    const business = app.business?.id,
      t = chosen;
    if (!business || !t) return;
    try {
      await call('template_delete', { business_id: business, id: t.id });
      openId = null;
      changed();
      say(`Deleted the template ${t.name}. Imported records are unchanged.`);
    } catch (e) {
      problem(e);
    }
  }
</script>

<div class="tpl">
  <Panel class="lead" r={40} fill="var(--satin)" edge="var(--ring-soft)">
    <h1>Import templates</h1>
    <p>A template remembers which column is which, for a bank or till that has no importer of its own.</p>
  </Panel>
  <div class="split">
    <ul class="list">
      {#each q.data ?? [] as t (t.id)}<li>
          <button class={['t', t.id === openId && 'on']} aria-current={t.id === openId} onclick={() => pick(t)}>
            <b>{breakable(t.name)}</b><span>{kinds[t.source_kind]}{t.builtin ? ', built in' : ''}</span>
          </button>
        </li>{:else}<li class="dim">
          {q.error?.message ?? 'No templates yet. Save one while importing a file, at the step “What will happen”.'}
        </li>{/each}
    </ul>
    {#if chosen}
      <div class="detail">
        {#if chosen.builtin}
          <h2>{chosen.name}</h2>
          <p class="dim">Built in, so it cannot be renamed or deleted.</p>
        {:else}
          <form onsubmit={(e) => (e.preventDefault(), void rename())}>
            <label class="field">Name<input bind:value={name} maxlength="100" /></label>
            <Button size="s" type="submit" disabled={!name.trim() || name.trim() === chosen.name}>Rename</Button>
          </form>
        {/if}
        <h3>Columns</h3>
        <dl>
          {#each chosen.mapping.filter((m) => m.column) as m (m.field)}<dt>{m.column}</dt>
            <dd>{fieldName(m.field)}</dd>{/each}
        </dl>
        {#if !chosen.builtin}
          {#if removing}
            <p>Delete this template? Files already imported stay as they are.</p>
            <div class="acts">
              <Button size="s" onclick={() => (removing = false)}>Keep it</Button>
              <Button size="s" tone="dark" onclick={remove}>Delete template</Button>
            </div>
          {:else}<div class="acts">
              <Button size="s" tone="quiet" onclick={() => (removing = true)}>Delete</Button>
            </div>{/if}
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .tpl {
    height: 100%;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    gap: 10px;
    padding: 12px 14px 14px 12px;
  }
  .tpl :global(.lead) {
    padding: 28px 84px 24px 32px;
  }
  h1 {
    font-size: 1.75rem;
    font-weight: 600;
    letter-spacing: -0.03em;
  }
  .tpl :global(.lead p) {
    color: var(--ink-2);
    margin-top: 6px;
  }
  .split {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr);
    gap: 12px;
    min-height: 0;
  }
  .list,
  .detail {
    overflow: auto;
    min-height: 0;
  }
  .t {
    display: grid;
    width: 100%;
    padding: 12px 20px;
    border-radius: var(--r-field);
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .t.on {
    background: var(--well);
  }
  b {
    font-weight: 560;
    overflow-wrap: anywhere;
  }
  .t span,
  .dim {
    color: var(--ink-2);
    font-size: var(--t-label);
  }
  li.dim {
    padding: 14px 20px;
  }
  .detail {
    background: var(--well);
    border-radius: var(--r-tile);
    padding: 22px 24px;
    display: grid;
    align-content: start;
    gap: 12px;
  }
  form {
    display: flex;
    gap: 8px;
    align-items: end;
  }
  form .field {
    flex: 1;
  }
  h2 {
    font-size: 1.25rem;
    font-weight: 600;
  }
  h3 {
    font-size: 0.9375rem;
    font-weight: 600;
  }
  dl {
    margin: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 6px 16px;
    font-size: var(--t-label);
  }
  dt {
    overflow-wrap: anywhere;
  }
  dd {
    margin: 0;
    color: var(--ink-2);
  }
  .acts {
    display: flex;
    gap: 8px;
  }
</style>
