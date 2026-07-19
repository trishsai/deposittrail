<script lang="ts">
  // The inside of a workspace's own sheet: satin lead panel, a scrolling body, one row of decisions.
  import type { Snippet } from 'svelte';
  import Panel from './Panel.svelte';
  let {
    title,
    sub = '',
    lead,
    children,
    footer,
  }: { title: string; sub?: string; lead?: Snippet; children: Snippet; footer?: Snippet } = $props();
</script>

<div class="surface">
  <Panel class="lead" r={40} fill="var(--satin)" edge="var(--ring-soft)">
    <h1>{title}</h1>
    {#if sub}<p class="sub">{sub}</p>{/if}
    {@render lead?.()}
  </Panel>
  <div class="body">{@render children()}</div>
  {#if footer}<footer>{@render footer()}</footer>{/if}
</div>

<style>
  .surface {
    height: 100%;
    display: flex;
    flex-direction: column;
    padding: 12px 14px 14px 12px;
  }
  .surface :global(.lead) {
    flex: none;
    padding: 24px 84px 22px 32px;
  }
  h1 {
    font-size: 1.75rem;
    font-weight: 600;
    letter-spacing: -0.03em;
    line-height: 1.14;
    max-width: 26em;
    text-wrap: balance;
    overflow-wrap: break-word;
  }
  .sub {
    margin-top: 8px;
    color: var(--ink-2);
    max-width: 76ch;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 18px 20px 12px;
  }
  footer {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-items: center;
    gap: 10px;
    padding: 10px 16px 6px;
  }
  .surface :global(h2) {
    font-size: 1.125rem;
    font-weight: 600;
    letter-spacing: -0.025em;
    margin-bottom: 8px;
  }
  .surface :global(.field) {
    display: grid;
    gap: 4px;
    min-width: 0;
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  .surface :global(.field :is(input, select, textarea)) {
    width: 100%;
    height: 40px;
    padding: 0 14px;
    border: 0;
    border-radius: var(--r-field);
    background: var(--sheet-2);
    box-shadow: inset 0 0 0 1px var(--line);
    color: var(--ink);
    font-size: var(--t-body);
  }
  .surface :global(.field textarea) {
    height: 72px;
    padding: 10px 14px;
    resize: vertical;
  }
  .surface :global(.note) {
    color: var(--ink-3);
    font-size: var(--t-label);
    max-width: 74ch;
  }
  .surface :global(.problem) {
    color: var(--st-late);
    font-size: var(--t-label);
  }
  .surface :global(.line) {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 16px;
    padding: 11px 0;
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .surface :global(.line > :first-child) {
    min-width: 0;
    overflow-wrap: break-word;
  }
  .surface :global(.line small) {
    display: block;
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .surface :global(.line > b) {
    white-space: nowrap;
  }
</style>
