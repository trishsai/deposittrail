<script lang="ts">
  // Removing an import: exactly what goes, and why the engine refuses when a decision depends on it.
  import { call } from '../api/client';
  import type { ImportBatch } from '../api/types';
  import { day, count, plural } from '../format';
  import { app, changed } from '../state/app.svelte';
  import { say } from '../state/toast.svelte';
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';
  import Panel from '../ui/Panel.svelte';
  import { breakable, kinds } from './labels';

  let { batch, ondone, close }: { batch: number; ondone?: () => void; close: () => void } = $props();

  let info = $state<ImportBatch | null>(null),
    refused = $state(''),
    busy = $state(false);
  $effect(() => {
    const id = app.business?.id;
    if (!id) return;
    void call('import_list', { business_id: id })
      .then((all) => (info = all.find((b) => b.batch_id === batch) ?? null))
      .catch((e) => (refused = String(e.message ?? e)));
  });

  async function undo() {
    const id = app.business?.id;
    if (!id || !info) return;
    busy = true;
    refused = '';
    try {
      const r = await call('import_undo', { business_id: id, batch_id: batch });
      ondone?.();
      changed();
      close();
      say(`Removed ${plural(r.removed_records, 'record')} from ${info.file_name}.`);
    } catch (e) {
      refused = e instanceof Error ? e.message : String(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="undo">
  <Panel class="lead" r={40} fill="var(--satin)" edge="var(--ring-soft)">
    <h1>Undo this import</h1>
    {#if info}<p>
        {breakable(info.file_name)}. {kinds[info.source_kind]}, imported {day(
          info.committed_at ?? '',
          app.business?.as_of_date ?? undefined,
        )}.
      </p>{/if}
  </Panel>
  <div class="body">
    {#if info}
      {#if info.status === 'undone'}
        <p>This import has already been undone.</p>
      {:else}
        <h2>What will be removed</h2>
        <ul>
          <li>
            Every record made from the {plural(info.counts.accepted, 'accepted row')} of this file, and the balances it stated.
          </li>
          <li>Matches the app made by itself using those records. Matching runs again afterwards.</li>
          {#if info.counts.needs_review + info.counts.rejected + info.counts.duplicate}<li>
              The list of rows that were not accepted ({count(
                info.counts.needs_review + info.counts.rejected + info.counts.duplicate,
              )}).
            </li>{/if}
        </ul>
        <p class="dim">
          Records from other files stay. The file can be imported again. If you approved a match or a bill that uses
          these records, the undo is refused until you take that decision back.
        </p>
      {/if}
    {:else if !refused}<p class="dim" role="status">Looking up the import.</p>{/if}
    {#if refused}<p class="refused" role="alert">
        <Icon name="gap" size={17} w={2} /><span><b>Nothing was removed.</b> {refused}</span>
      </p>{/if}
  </div>
  <footer>
    <Button onclick={close}>Keep it</Button>
    <Button tone="dark" {busy} disabled={!info || info.status !== 'committed'} onclick={undo}>Undo this import</Button>
  </footer>
</div>

<style>
  .undo {
    height: 100%;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr) auto;
    padding: 12px 14px 14px 12px;
  }
  .undo :global(.lead) {
    padding: 28px 84px 26px 32px;
  }
  h1 {
    font-size: 1.75rem;
    font-weight: 600;
    letter-spacing: -0.03em;
  }
  .undo :global(.lead p) {
    color: var(--ink-2);
    margin-top: 6px;
    overflow-wrap: anywhere;
  }
  .body {
    overflow: auto;
    padding: 24px 32px;
    display: grid;
    align-content: start;
    gap: 14px;
    max-width: 74ch;
  }
  h2 {
    font-size: 1.1875rem;
    font-weight: 600;
  }
  ul {
    display: grid;
    gap: 8px;
  }
  li {
    padding-left: 18px;
    position: relative;
  }
  li::before {
    content: '';
    position: absolute;
    left: 2px;
    top: 9px;
    width: 7px;
    height: 1.6px;
    background: var(--ink);
  }
  .dim {
    color: var(--ink-2);
  }
  .refused {
    display: flex;
    gap: 10px;
    padding: 14px 16px;
    border-radius: var(--r-field);
    background: var(--st-late-bg);
    color: var(--st-late);
  }
  .refused :global(svg) {
    flex: none;
    margin-top: 2px;
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    padding: 8px 18px 0;
  }
</style>
