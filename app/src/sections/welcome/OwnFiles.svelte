<script lang="ts">
  // The three things a business needs before its files can be read. Grows from its button.
  import { call } from '../../lib/api/client';
  import { openBusiness } from '../../lib/state/app.svelte';
  import { problem } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  let { close }: { close: () => void } = $props();

  const zones = Intl.supportedValuesOf('timeZone');
  const here = Intl.DateTimeFormat().resolvedOptions().timeZone;
  let name = $state(''),
    currency = $state('USD'),
    timezone = $state(zones.includes(here) ? here : 'UTC'),
    busy = $state(false),
    first: HTMLInputElement | undefined = $state();
  $effect(() => first?.focus());

  async function create(e: SubmitEvent) {
    e.preventDefault();
    if (!name.trim()) return;
    busy = true;
    try {
      const b = await call('business_create', { name: name.trim(), currency, timezone });
      await openBusiness(b.id);
    } catch (err) {
      busy = false;
      problem(err);
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<form onsubmit={create} onkeydown={(e) => e.key === 'Escape' && close()} aria-label="Your business">
  <label>Business name<input bind:this={first} bind:value={name} required maxlength="80" autocomplete="off" /></label>
  <div class="pair">
    <label>
      Currency
      <select bind:value={currency}>
        {#each ['USD', 'CAD', 'GBP', 'EUR', 'AUD', 'NZD', 'CHF', 'SEK', 'NOK', 'DKK', 'INR', 'JPY'] as c (c)}
          <option>{c}</option>
        {/each}
      </select>
    </label>
    <label>
      Time zone
      <select bind:value={timezone}>
        {#each zones.includes(timezone) ? zones : [timezone, ...zones] as z (z)}<option value={z}>
            {z.replaceAll('_', ' ')}
          </option>{/each}
      </select>
    </label>
  </div>
  <div class="row">
    <Button size="s" tone="quiet" onclick={close}>Cancel</Button>
    <Button size="s" tone="dark" type="submit" {busy} disabled={!name.trim()}>Create business</Button>
  </div>
</form>

<style>
  form {
    width: 360px;
    display: grid;
    gap: 10px;
    padding: 18px 20px;
    border-radius: 30px;
    background: var(--sheet);
    box-shadow: var(--sh-sheet);
    transform-origin: 0 0;
    animation: grow 340ms var(--drawer);
  }
  @keyframes grow {
    from {
      transform: scale(0.5);
      opacity: 0;
    }
  }
  label {
    display: grid;
    gap: 5px;
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  input,
  select {
    height: 40px;
    width: 100%;
    padding: 0 12px;
    border-radius: var(--r-field);
    border: 0;
    background: var(--pearl);
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--ink);
    font-size: var(--t-body);
    user-select: text;
    -webkit-user-select: text;
  }
  .pair {
    display: grid;
    grid-template-columns: 96px minmax(0, 1fr);
    gap: 10px;
  }
  .row {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
    margin-top: 4px;
  }
</style>
