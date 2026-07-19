<script lang="ts">
  // The investigator on its own surface, for questions that are not about one record.
  import type { RecordRef } from '../api/types';
  import Panel from '../ui/Panel.svelte';
  import Investigate from './Investigate.svelte';
  let { ref = null }: { ref?: RecordRef | null; close: () => void } = $props();
  const context = $derived(ref?.kind === 'investigation' ? null : ref);
</script>

<div class="is">
  <Panel class="lead" r={40} fill="var(--satin)" edge="var(--ring-soft)">
    <h1>Ask about your records</h1>
    <p>Every answer lists what was checked and links to the records it used.</p>
  </Panel>
  <div class="body"><Investigate {context} /></div>
</div>

<style>
  .is {
    height: 100%;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    gap: 12px;
    padding: 12px 14px 14px 12px;
  }
  .is :global(.lead) {
    padding: 26px 84px 24px 30px;
  }
  h1 {
    font-size: 1.875rem;
    font-weight: 600;
    letter-spacing: -0.033em;
    line-height: 1.1;
  }
  p {
    color: var(--ink-2);
    margin-top: 8px;
  }
  .body {
    overflow: auto;
    padding: 6px 24px 20px;
  }
  .body > :global(.inv) {
    max-width: 640px;
  }
</style>
