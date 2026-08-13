<script lang="ts">
  // Take one business out as a file, or remove it for good after typing its name.
  import { call, isTauri, pickSavePath, revealFile } from '../../lib/api/client';
  import type { ExportResult } from '../../lib/api/types';
  import { app, boot, changed } from '../../lib/state/app.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import { count } from '../../lib/format';
  import Button from '../../lib/ui/Button.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import { gigabytes } from './words';

  let { close }: { close: () => void } = $props();
  const business = app.business!;
  let out = $state.raw<ExportResult | null>(null),
    typed = $state(''),
    busy = $state('');

  async function exportAll() {
    const dest_path = await pickSavePath(`${business.name}.zip`);
    if (isTauri && !dest_path) return;
    busy = 'export';
    try {
      out = await call('export_business', { business_id: business.id, dest_path });
      changed();
      say('Export written.');
    } catch (e) {
      problem(e);
    }
    busy = '';
  }
  async function remove(e: SubmitEvent) {
    e.preventDefault();
    if (typed !== business.name) return;
    busy = 'delete';
    try {
      await call('delete_business_data', { business_id: business.id, confirm_name: typed });
      close();
      await boot();
      say(`${business.name} was deleted.`);
    } catch (err) {
      busy = '';
      problem(err);
    }
  }
</script>

<SheetFrame
  size="small"
  title={business.name}
  sub="Export or delete this business only. Other businesses are not touched."
>
  <section class="well fields">
    <h2>Export</h2>
    <p class="note">A zip with every table as a file, plus the originals you imported. It is not locked.</p>
    <div class="actions"><Button tone="dark" busy={busy === 'export'} onclick={exportAll}>Export</Button></div>
    {#if out}
      <p class="note path" role="status">
        {gigabytes(out.bytes)}{out.rows === null ? '' : `, ${count(out.rows)} rows,`} written to {out.path}
      </p>
      {#if isTauri}<div class="actions"><Button onclick={() => revealFile(out!.path)}>Show file</Button></div>{/if}
    {/if}
  </section>
  <form class="well fields" onsubmit={remove}>
    <h2>Delete</h2>
    <p class="note">
      Removes this business, its records and the stored copies of its files. This cannot be undone. Backups you made
      earlier are kept.
    </p>
    <label>
      Type {business.name} to confirm
      <input bind:value={typed} autocomplete="off" spellcheck="false" />
    </label>
    <div class="actions">
      <Button type="submit" busy={busy === 'delete'} disabled={typed !== business.name}>Delete this business</Button>
    </div>
  </form>
</SheetFrame>

<style>
  .path {
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
  }
</style>
