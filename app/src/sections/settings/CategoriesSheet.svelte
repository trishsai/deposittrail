<script lang="ts">
  // Rename, recolour and add categories. Colours are the palette that stays readable in both themes.
  import { call } from '../../lib/api/client';
  import type { Category } from '../../lib/api/types';
  import { catColor, palette } from '../../lib/design/category';
  import { app, changed } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Frame from './Frame.svelte';
  import Swatches from './Swatches.svelte';

  const id = app.business!.id;
  const list = query('categories_list', () => ({ business_id: id }));
  let open = $state(0),
    name = $state(''),
    colour = $state(palette[0]!),
    busy = $state(false);

  async function update(c: Category, patch: { name?: string; colour_key?: string; custom_colour?: string }) {
    try {
      await call('category_update', { business_id: id, id: c.id, ...patch });
      changed();
      say(patch.name ? `Renamed to ${patch.name}.` : `New colour for ${c.name}.`);
    } catch (e) {
      problem(e);
    }
  }
  const rename = (c: Category, input: HTMLInputElement) => {
    const next = input.value.trim();
    if (!next) input.value = c.name;
    else if (next !== c.name) void update(c, { name: next });
  };
  async function add(e: SubmitEvent) {
    e.preventDefault();
    if (!name.trim()) return;
    busy = true;
    try {
      await call('category_create', { business_id: id, name: name.trim(), kind: 'expense', colour_key: colour });
      changed();
      say(`Added ${name.trim()}.`);
      name = '';
    } catch (err) {
      problem(err);
    }
    busy = false;
  }
</script>

<Frame title="Categories" note="Names and colours used wherever money out is grouped.">
  <form class="fields add" onsubmit={add}>
    <label>New spending category<input bind:value={name} maxlength="60" autocomplete="off" /></label>
    <Swatches label="Colour of the new category" value={colour} pick={(c) => (colour = c)} />
    <div class="actions"><Button type="submit" tone="dark" {busy} disabled={!name.trim()}>Add category</Button></div>
  </form>
  {#if list.error}<p class="plain" role="alert">{list.error.message}</p>{/if}
  <ul>
    {#each list.data ?? [] as c (c.id)}
      <li>
        <button
          class="dot"
          aria-label="Change colour of {c.name}"
          aria-expanded={open === c.id}
          onclick={() => (open = open === c.id ? 0 : c.id)}
        >
          <i style:background={catColor(c)}></i>
        </button>
        <input
          aria-label="Name of {c.name}"
          value={c.name}
          maxlength="60"
          onblur={(e) => rename(c, e.currentTarget)}
          onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
        />
        {#if open === c.id}
          <div class="pick">
            <Swatches
              label="Colour of {c.name}"
              value={c.custom_colour ? '' : c.colour_key}
              pick={(k) => update(c, { colour_key: k, custom_colour: '' })}
            />
          </div>
        {/if}
      </li>
    {/each}
  </ul>
</Frame>

<style>
  .add {
    padding-bottom: 20px;
    border-bottom: 1px solid var(--line);
  }
  li {
    display: grid;
    grid-template-columns: 40px minmax(0, 1fr);
    align-items: center;
    column-gap: 8px;
    padding: 4px 0;
  }
  .dot {
    height: 40px;
    border-radius: 50%;
    display: grid;
    place-items: center;
  }
  i {
    width: 18px;
    height: 18px;
    border-radius: 50%;
  }
  input {
    height: 40px;
    min-width: 0;
    padding: 0 12px;
    border: 0;
    border-radius: var(--r-field);
    background: transparent;
    user-select: text;
    -webkit-user-select: text;
  }
  input:hover,
  input:focus {
    background: var(--pearl);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .pick {
    grid-column: 2;
    padding: 6px 0 8px;
  }
</style>
