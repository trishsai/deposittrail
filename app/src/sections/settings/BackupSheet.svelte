<script lang="ts">
  // Back up everything with a passphrase, or look inside a backup before replacing anything.
  import { call, isTauri, pickFiles, pickSavePath, revealFile } from '../../lib/api/client';
  import type { BackupInfo, ExportResult } from '../../lib/api/types';
  import { boot, changed } from '../../lib/state/app.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import { stamp } from '../../lib/format';
  import Button from '../../lib/ui/Button.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import { gigabytes } from './words';

  // The welcome screen opens this with `fresh`: nothing is here yet, so there is only restoring.
  let { close, fresh = false }: { close: () => void; fresh?: boolean } = $props();
  let pass = $state(''),
    again = $state(''),
    made = $state.raw<ExportResult | null>(null),
    path = $state(''),
    openPass = $state(''),
    found = $state.raw<BackupInfo | null>(null),
    busy = $state('');
  const ready = $derived(pass.length >= 8 && pass === again);

  async function create(e: SubmitEvent) {
    e.preventDefault();
    if (!ready) return;
    const name = `DepositTrail backup ${new Date().toISOString().slice(0, 10)}.dtbackup`;
    const dest_path = await pickSavePath(name);
    if (isTauri && !dest_path) return;
    busy = 'create';
    try {
      made = await call('backup_create', { passphrase: pass, dest_path });
      changed();
      pass = again = '';
      say('Backup written.');
    } catch (err) {
      problem(err);
    }
    busy = '';
  }
  async function choose() {
    const [file] = await pickFiles(false);
    if (file) path = file;
  }
  async function inspect(e: SubmitEvent) {
    e.preventDefault();
    busy = 'inspect';
    try {
      found = await call('backup_inspect', { path: path.trim(), passphrase: openPass });
    } catch (err) {
      found = null;
      problem(err);
    }
    busy = '';
  }
  async function restore() {
    busy = 'restore';
    try {
      const info = await call('backup_restore', { path: path.trim(), passphrase: openPass });
      close();
      await boot();
      changed();
      say(info.safety_copy ? `Restored. What was here before is saved at ${info.safety_copy}` : 'Restored.');
    } catch (err) {
      busy = '';
      problem(err);
    }
  }
</script>

<SheetFrame
  size="medium"
  title={fresh ? 'Restore a backup' : 'Backup and restore'}
  sub="A backup holds every business and the original files, locked with your passphrase."
>
  {#if !fresh}<form class="well fields" onsubmit={create}>
      <h2>Make a backup</h2>
      <label>
        Passphrase<input type="password" bind:value={pass} autocomplete="new-password" aria-describedby="pass-hint" />
      </label>
      <label>Type it again<input type="password" bind:value={again} autocomplete="new-password" /></label>
      <span class="hint" id="pass-hint">At least 8 characters. It cannot be recovered if you forget it.</span>
      <div class="actions">
        <Button type="submit" tone="dark" busy={busy === 'create'} disabled={!ready}>Back up</Button>
        {#if again && pass !== again}<span class="hint">The two do not match yet.</span>{/if}
      </div>
      {#if made}
        <p class="note path" role="status">{gigabytes(made.bytes)} written to {made.path}</p>
        {#if isTauri}<div class="actions"><Button onclick={() => revealFile(made!.path)}>Show file</Button></div>{/if}
      {/if}
    </form>{/if}
  <form class="well fields" onsubmit={inspect}>
    <h2>{fresh ? 'Your backup' : 'Restore from a backup'}</h2>
    <label class="wide">
      Backup file
      <span class="file">
        <input autocomplete="off" class="field" bind:value={path} oninput={() => (found = null)} spellcheck="false" />
        {#if isTauri}<Button onclick={choose}>Choose file</Button>{/if}
      </span>
    </label>
    <label>Its passphrase<input type="password" bind:value={openPass} autocomplete="off" /></label>
    <div class="actions">
      <Button type="submit" busy={busy === 'inspect'} disabled={!path.trim() || !openPass}>Look inside</Button>
    </div>
    {#if found}
      <p class="note">
        Made {stamp(found.created_at)}. Holds {found.businesses.join(', ') || 'no business'}.
      </p>
      <p class="note">
        {fresh
          ? 'No business is on this computer yet, so nothing is replaced.'
          : 'Restoring replaces everything on this computer with this backup. A copy of what is here now is saved first.'}
      </p>
      <div class="actions">
        <Button tone="dark" busy={busy === 'restore'} onclick={restore}>
          {fresh ? 'Restore this backup' : 'Replace with this backup'}
        </Button>
      </div>
    {/if}
  </form>
</SheetFrame>

<style>
  .well {
    align-content: start;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
  }
  .well > :global(:not(label)),
  .wide {
    grid-column: 1 / -1;
  }
  .file {
    display: flex;
    gap: 8px;
  }
  .path {
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
  }
</style>
