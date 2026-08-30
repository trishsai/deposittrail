<script lang="ts">
  // A renewal date from a contract the owner holds.
  import { call } from '../../lib/api/client';
  import { app, changed } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { say } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import { dateFault } from '../../lib/format';
  import DateField from '../../lib/ui/DateField.svelte';

  let { seriesId = 0, close }: { seriesId?: number; close: () => void } = $props();
  const list = query('recurring_list', () => (app.business ? { business_id: app.business.id } : null));
  const rows = $derived([...(list.data?.rows ?? [])].sort((a, b) => a.name.localeCompare(b.name)));
  // svelte-ignore state_referenced_locally
  let id = $state(seriesId),
    date = $state(''),
    note = $state(''),
    error = $state(''),
    busy = $state(false);
  const asOf = app.business?.as_of_date ?? new Date().toISOString().slice(0, 10);
  const past = $derived(dateFault(date, asOf));
  async function save(e: Event) {
    e.preventDefault();
    const business_id = app.business?.id;
    if (!business_id) return;
    if (!id) return (error = 'Choose which charge this contract is for.');
    if (!date) return (error = 'Enter the renewal date.');
    if (past) return (error = `That date has passed. ${past}`);
    error = '';
    busy = true;
    try {
      const s = await call('contract_date_add', {
        business_id,
        series_id: Number(id),
        renews_on: date,
        note: note.trim() || null,
      });
      changed();
      say(`Renewal date saved for ${s.name}.`);
      close();
    } catch (err) {
      error = err instanceof Error ? err.message : String(err);
    } finally {
      busy = false;
    }
  }
</script>

<SheetFrame
  size="small"
  ready={!!list.data || !!list.error}
  title="Add a renewal date"
  sub="From a contract or an agreement you hold, so it shows before the charge does."
>
  <form class="well" id="renewal" onsubmit={save} novalidate>
    <label class="field">
      Charge
      <select bind:value={id} aria-invalid={!!error && !id}>
        <option value={0} disabled>Choose a charge</option>
        {#each rows as r (r.ref.id)}<option value={r.ref.id}>{r.name}</option>{/each}
      </select>
    </label>
    <label class="field">
      Renews on<DateField min={asOf} aria-invalid={!!past || (!!error && !date)} bind:value={date} />
    </label>
    <label class="field">Note, optional<input autocomplete="off" bind:value={note} maxlength="200" /></label>
    {#if error}<p class="problem" role="alert">{error}</p>{/if}
  </form>
  {#snippet footer()}
    <Button onclick={close}>Close without saving</Button>
    <Button tone="dark" type="submit" form="renewal" {busy}>Save date</Button>
  {/snippet}
</SheetFrame>

<style>
  form {
    display: grid;
    gap: 14px;
  }
</style>
