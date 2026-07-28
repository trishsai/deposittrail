<script lang="ts">
  import { query } from '../../lib/state/query.svelte';
  import Frame from './Frame.svelte';
  const info = query('app_info', () => ({}));
  const parts = [
    ['DepositTrail', 'MIT licence'],
    ['Tauri', 'MIT or Apache 2.0'],
    ['Svelte', 'MIT licence'],
    ['SQLite', 'Public domain'],
    ['Instrument Sans', 'SIL Open Font Licence 1.1'],
    ['Fraunces', 'SIL Open Font Licence 1.1'],
  ];
</script>

<Frame title="About DepositTrail" note="Follows your money from each sale to the bank. It runs on this computer.">
  {#if info.data}
    <p class="plain num">
      Version {info.data.version} · data format {info.data.schema_version} · {info.data.platform}
    </p>
  {/if}
  <section>
    <h2>Licences</h2>
    <ul>
      {#each parts as [name, licence] (name)}<li><span>{name}</span><span>{licence}</span></li>{/each}
    </ul>
  </section>
</Frame>

<style>
  li {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    padding: 9px 0;
    box-shadow: inset 0 -1px 0 var(--line);
    font-size: var(--t-label);
  }
  li span:last-child {
    color: var(--ink-3);
  }
</style>
