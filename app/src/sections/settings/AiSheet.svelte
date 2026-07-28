<script lang="ts">
  // The local model: what is there, how to get it, and the switch. Nothing here leaves the computer.
  import { call } from '../../lib/api/client';
  import { query } from '../../lib/state/query.svelte';
  import { changed } from '../../lib/state/app.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import { gigabytes } from './words';
  import Button from '../../lib/ui/Button.svelte';
  import Frame from './Frame.svelte';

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

<Frame title="Local AI" note="Optional. Everything else in the app works without it.">
  <section>
    <h2>{state}</h2>
    {#if status.error}<p class="plain" role="alert">{status.error.message}</p>{/if}
    {#if s}<p class="plain">{s.memory_note}</p>{/if}
  </section>
  <label class="switch">
    <input
      type="checkbox"
      checked={on}
      onchange={(e) =>
        set('ai.enabled', e.currentTarget.checked, e.currentTarget.checked ? 'Local AI is on.' : 'Local AI is off.')}
    />
    Use a local model when one is available
  </label>
  {#if s?.models.length}
    <div class="fields">
      <label>
        Model
        <select
          value={s.selected_model ?? ''}
          disabled={!on}
          onchange={(e) => set('ai.model', e.currentTarget.value, `Using ${e.currentTarget.value}.`)}
        >
          {#each s.models as m (m.name)}
            <option value={m.name}>{m.name}{m.size_bytes ? ` · ${gigabytes(m.size_bytes)} on disk` : ''}</option>
          {/each}
        </select>
      </label>
      <div class="actions"><Button onclick={stop}>Stop now</Button></div>
    </div>
  {:else if s}
    <section>
      <h2>How to install</h2>
      <ol>
        <li>Install Ollama from ollama.com.</li>
        <li>In a terminal, run <code>ollama pull qwen3.5:4b</code>.</li>
        <li>Come back here. The model appears in this list.</li>
      </ol>
    </section>
  {/if}
</Frame>

<style>
  .switch {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 40px;
  }
  .switch input {
    width: 18px;
    height: 18px;
    accent-color: var(--ink);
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
