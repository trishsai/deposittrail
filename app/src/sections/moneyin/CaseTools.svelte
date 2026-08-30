<script lang="ts">
  // A note and a snooze date for one review item. Both are saved by the engine and can be undone.
  import { call } from '../../lib/api/client';
  import type { ExceptionSummary } from '../../lib/api/types';
  import { dateFault, day } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import { caseDecision } from './decisions';
  import Why from '../../lib/ui/Why.svelte';
  import DateField from '../../lib/ui/DateField.svelte';
  // `draft` is also the note kept with a decision, so there is one note field per item.
  let {
    item,
    draft: note = $bindable(''),
    ondecided,
  }: { item: ExceptionSummary; draft?: string; ondecided?: (what: string) => void } = $props();
  const uid = $props.id();
  const business_id = app.business!.id;
  let until = $state(''),
    busy = $state(false);
  $effect(() => {
    note = item.note ?? '';
    until = '';
  });
  /** The day after today in the business's calendar, so a snooze is always in the future. */
  const tomorrow = $derived.by(() => {
    const base = app.business?.as_of_date ?? new Date().toISOString().slice(0, 10);
    return new Date(Date.parse(base + 'T00:00:00Z') + 864e5).toISOString().slice(0, 10);
  });
  async function save() {
    busy = true;
    await caseDecision(
      business_id,
      () => call('exception_note', { business_id, id: item.id, note: note.trim() || null }),
      'Note saved.',
    );
    busy = false;
  }
  async function snooze() {
    busy = true;
    const r = await caseDecision(
      business_id,
      () => call('exception_snooze', { business_id, id: item.id, until }),
      `Snoozed until ${day(until)}.`,
    );
    busy = false;
    if (r) ondecided?.('Snoozed');
  }
</script>

<div class="tools">
  <form
    onsubmit={(e) => {
      e.preventDefault();
      void save();
    }}
  >
    <label for="{uid}-n">Your note</label>
    <textarea
      spellcheck="true"
      class="field"
      id="{uid}-n"
      rows="3"
      maxlength="1000"
      bind:value={note}
      placeholder="What you checked or who you asked"></textarea>
    <Button size="s" type="submit" disabled={note === (item.note ?? '') || busy}>Save note</Button>
  </form>
  {#if item.status === 'open'}
    <form
      novalidate
      onsubmit={(e) => {
        e.preventDefault();
        void snooze();
      }}
    >
      <label for="{uid}-s">Snooze until</label>
      <DateField id="{uid}-s" min={tomorrow} aria-invalid={!!dateFault(until, tomorrow)} bind:value={until} />
      <Why text={dateFault(until, tomorrow)} />
      <Button size="s" type="submit" disabled={!until || until < tomorrow || busy}>Snooze</Button>
    </form>
  {/if}
</div>

<style>
  .tools {
    display: grid;
    gap: 14px;
  }
  form {
    display: grid;
    gap: 6px;
    justify-items: start;
  }
  label {
    font-size: var(--t-label);
    color: var(--ink-2);
    font-weight: 560;
  }
</style>
