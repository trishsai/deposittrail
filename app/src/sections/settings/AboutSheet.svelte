<script lang="ts">
  import { surface } from '../../lib/evidence/open';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  const info = query('app_info', () => ({}));
  const parts = [
    ['DepositTrail', 'MIT license'],
    ['Tauri', 'MIT or Apache 2.0'],
    ['Svelte', 'MIT license'],
    ['SQLite', 'Public domain'],
    ['Instrument Sans', 'SIL Open Font License 1.1'],
    ['Fraunces', 'SIL Open Font License 1.1'],
  ];
  async function licences(e: Event) {
    const from = surface(e);
    try {
      openLayer(from, (await import('./LicencesSheet.svelte')).default, {}, 'License texts');
    } catch (err) {
      problem(err);
    }
  }
</script>

<SheetFrame
  size="small"
  ready={!!info.data}
  title="About DepositTrail"
  sub="Follows your money from each sale to the bank. It runs on this computer."
>
  {#if info.data}
    <p class="note num version">
      Version {info.data.version} for {info.data.platform === 'macos'
        ? 'macOS'
        : info.data.platform === 'windows'
          ? 'Windows'
          : info.data.platform}, data format {info.data.schema_version}
    </p>
  {/if}
  <section class="well">
    <h2>Licenses</h2>
    <ul>
      {#each parts as [name, licence] (name)}<li><span>{name}</span><span>{licence}</span></li>{/each}
    </ul>
  </section>
  {#snippet footer()}<Button onclick={licences}>All license texts</Button>{/snippet}
</SheetFrame>

<style>
  .version {
    margin: 0 6px 10px;
  }
  li {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    padding: 9px 0;
    font-size: var(--t-label);
  }
  li + li {
    box-shadow: inset 0 1px 0 var(--line);
  }
  li span:last-child {
    color: var(--ink-3);
  }
</style>
