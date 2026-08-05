<script lang="ts">
  // The figures on the shelf, side by side above the S curve. Each one is a door to its rows.
  import { surface } from '../evidence/open';

  let {
    items,
    top,
  }: {
    items: { label: string; value: string; neg?: boolean; onopen: (el: HTMLElement) => void }[];
    top: number;
  } = $props();
</script>

<div class="figures" style:top="{top}px" style:grid-template-columns="repeat({items.length}, minmax(0, 1fr))">
  {#each items as f (f.label)}<button onclick={(e) => f.onopen(surface(e))}>
      <span>{f.label}</span><b class={['num', f.neg && 'neg']}>{f.value}</b>
    </button>{/each}
</div>

<style>
  .figures {
    position: absolute;
    left: 14px;
    right: 14px;
    display: grid;
    padding-top: 10px;
  }
  button {
    position: relative;
    display: grid;
    align-content: center;
    justify-items: start;
    height: 62px;
    min-width: 0;
    padding: 0 12px 0 20px;
    border-radius: 20px;
  }
  button + button::before {
    content: '';
    position: absolute;
    left: 0;
    top: 6px;
    bottom: 6px;
    width: 1.5px;
    background: var(--rule);
  }
  button:hover {
    background: color-mix(in srgb, var(--pearl) 45%, transparent);
  }
  span {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--t-label);
    line-height: 1.2;
    color: var(--ink-2);
  }
  b {
    font-size: var(--t-figure);
    font-weight: 600;
    letter-spacing: -0.032em;
    line-height: 1.2;
    white-space: nowrap;
  }
  .neg {
    color: var(--st-late);
  }
</style>
