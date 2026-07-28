<script lang="ts">
  // The shape every settings sheet shares: a satin heading, then one scrolling column.
  import type { Snippet } from 'svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  let { title, note, children }: { title: string; note?: string; children: Snippet } = $props();
</script>

<div class="frame">
  <Panel class="lead" r={40} fill="var(--satin)" edge="var(--ring-soft)">
    <h1>{title}</h1>
    {#if note}<p>{note}</p>{/if}
  </Panel>
  <div class="scroll"><div class="column">{@render children()}</div></div>
</div>

<style>
  .frame {
    height: 100%;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    padding: 12px 14px 14px 12px;
  }
  .frame :global(.lead) {
    padding: 28px 84px 26px 32px;
  }
  h1 {
    font-size: 1.75rem;
    font-weight: 600;
    letter-spacing: -0.03em;
    line-height: 1.12;
    overflow-wrap: anywhere;
  }
  p {
    color: var(--ink-2);
    font-size: var(--t-label);
    max-width: 70ch;
    margin-top: 8px;
  }
  .scroll {
    overflow: auto;
    overscroll-behavior: contain;
    padding: 20px 32px 24px;
  }
  .column {
    max-width: 640px;
    display: grid;
    gap: 22px;
    align-content: start;
  }
  .column :global(h2) {
    font-size: var(--t-body);
    font-weight: 600;
    margin-bottom: 8px;
  }
  .column :global(.plain) {
    color: var(--ink-2);
    font-size: var(--t-label);
    max-width: 62ch;
  }
</style>
