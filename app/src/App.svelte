<!-- Placeholder. The UI package replaces this; it only proves the transport works. -->
<script lang="ts">
  import { call } from './lib/api/client';

  const info = call('app_info', {});
</script>

<main data-tauri-drag-region>
  <h1>DepositTrail</h1>
  {#await info}
    <p>Connecting…</p>
  {:then value}
    <p>Version {value.version}, schema {value.schema_version}</p>
  {:catch error}
    <p role="alert">{error.message}</p>
  {/await}
</main>

<style>
  main {
    font-family: system-ui, sans-serif;
    padding: 3rem;
  }
</style>
