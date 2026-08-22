<script lang="ts">
  // The local model: what is there, how to get it, and the switch. Nothing here leaves the computer.
  import { call } from '../../lib/api/client';
  import { query } from '../../lib/state/query.svelte';
  import { changed } from '../../lib/state/app.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import { gigabytes } from './words';
  import Button from '../../lib/ui/Button.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';

  const status = query('agent_status', () => ({}));
  const settings = query('settings_get', () => ({}));
  const on = $derived(settings.data?.values['ai.enabled'] !== false);
  const s = $derived(status.data);

  async function set(key: string, value: unknown, done: string) {
    try {
      await call('settings_set', { key, value });
      changed();
      say(done);
    } catch (e) {
      problem(e);
    }
  }
  async function stop() {
    try {
      const { released } = await call('agent_release', {});
      changed();
      say(released ? 'The model is unloaded.' : 'No model was running.');
    } catch (e) {
      problem(e);
    }
  }
  const state = $derived(
    !s
      ? 'Looking for a local model'
      : !s.installed
        ? 'Ollama is not installed'
        : !s.models.length
          ? 'Ollama is installed, with no model yet'
          : s.running
            ? 'A model runtime is running now'
            : 'Ready. It starts when an investigation needs it',
  );
</script>

<SheetFrame
  size="medium"
  ready={!!s || !!status.error}
  title="Local AI"
  sub="Optional. Everything else in the app works without it."
>
  <section class="well">
    <h2>{state}</h2>
    {#if status.error}<p class="note" role="alert">{status.error.message}</p>{/if}
    {#if s}<p class="note">{s.memory_note}</p>{/if}
  </section>
  <label class="well choice hov">
    <input
      type="checkbox"
      checked={on}
      onchange={(e) =>
        set('ai.enabled', e.currentTarget.checked, e.currentTarget.checked ? 'Local AI is on.' : 'Local AI is off.')}
    />
    Use a local model when one is available
  </label>
  {#if s?.models.length}
    <div class="well fields">
      <label>
        Model
        <select
          value={s.selected_model ?? ''}
          disabled={!on}
          onchange={(e) => set('ai.model', e.currentTarget.value, `Using ${e.currentTarget.value}.`)}
        >
          {#each s.models as m (m.name)}
            <option value={m.name}>{m.name}{m.size_bytes ? `, ${gigabytes(m.size_bytes)} on disk` : ''}</option>
          {/each}
        </select>
      </label>
      <div class="actions"><Button onclick={stop}>Stop now</Button></div>
    </div>
  {:else if s}
    <section class="well">
      <h2>How to install</h2>
      <ol>
        <li>Install Ollama from ollama.com.</li>
        <li>In a terminal, run <code>ollama pull qwen3.5:4b</code>.</li>
        <li>Come back here. The model appears in this list.</li>
      </ol>
    </section>
  {/if}
</SheetFrame>

<style>
  .choice {
    font-size: var(--t-body);
    margin-top: 10px;
  }
  .well {
    margin-top: 10px;
  }
  .well:first-child {
    margin-top: 0;
  }
  ol {
    display: grid;
    gap: 6px;
    padding-left: 18px;
    list-style: decimal;
    color: var(--ink-2);
    font-size: var(--t-label);
  }
  code {
    user-select: text;
    -webkit-user-select: text;
  }
</style>
