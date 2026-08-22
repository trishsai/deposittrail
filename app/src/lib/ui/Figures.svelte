<script lang="ts" module>
  export interface Figure {
    label: string;
    /** Leave it out while loading. The space stays. */
    value?: string;
    neg?: boolean;
    /** A quiet comparison at the end of the line, such as "was 3.75%". */
    note?: string;
    /** A small run of bars, with the latest ones marked. */
    spark?: { values: number[]; on: number[] };
    /** There are no records behind this figure. */
    missing?: boolean;
    pressed?: boolean;
    title?: string;
    aria?: string;
    onopen?: (el: HTMLElement) => void;
  }
</script>

<script lang="ts">
  // The figures on the shelf, side by side above the S curve. Each one is a door to its rows.
  // Every section uses this strip, so the same line of the window always holds the same thing.
  import { surface } from '../evidence/open';
  import Micro from './Micro.svelte';
  import Missing from './Missing.svelte';

  let { items, top }: { items: Figure[]; top: number } = $props();
</script>

{#snippet inside(f: Figure)}
  <span>{f.label}</span>
  {#if f.missing}<Missing compact reason="" />
  {:else}<b class={['num', f.neg && 'neg']}>{f.value ?? '\u00a0'}</b>{/if}
  {#if f.spark?.values.length}<i class="end"><Micro values={f.spark.values} on={f.spark.on} /></i>
  {:else if f.note}<small class="end num">{f.note}</small>{/if}
{/snippet}

<div class="figures" style:top="{top}px" style:grid-template-columns="repeat({items.length}, minmax(0, 1fr))">
  {#each items as f (f.label)}{#if f.onopen && !f.missing}<button
        class="fig"
        title={f.title}
        aria-label={f.aria}
        aria-pressed={f.pressed}
        onclick={(e) => f.onopen!(surface(e))}
      >
        {@render inside(f)}
      </button>{:else}<div class="fig">{@render inside(f)}</div>{/if}{/each}
</div>

<style>
  .figures {
    position: absolute;
    left: calc(var(--st-x) - 16px);
    right: calc(var(--st-x) - 16px);
    height: 86px;
    display: grid;
    align-items: center;
  }
  /* Label over figure on the left. Whatever goes with the figure sits on its baseline, at the right. */
  .fig {
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    grid-template-rows: 17px 27px;
    align-content: center;
    column-gap: 8px;
    height: 62px;
    min-width: 0;
    padding: 0 16px;
    border-radius: 20px;
    color: var(--on-shelf);
    text-align: left;
  }
  .fig + .fig::before {
    content: '';
    position: absolute;
    left: -1px;
    top: 8px;
    bottom: 8px;
    width: 1.5px;
    background: var(--rule);
  }
  .fig::after {
    content: '';
    position: absolute;
    inset: 0 5px;
    z-index: -1;
    border-radius: inherit;
    background: var(--on-shelf-hover);
    box-shadow: var(--sh-lift);
    opacity: 0;
    transition: opacity 160ms ease;
  }
  .figures {
    isolation: isolate;
  }
  @media (hover: hover) and (pointer: fine) {
    button:hover::after {
      opacity: 1;
      transition-duration: 90ms;
    }
  }
  button:active {
    transform: scale(0.985);
  }
  button {
    transition: transform var(--d-press) ease-out;
  }
  [aria-pressed='true'] {
    color: var(--on-pearl);
  }
  [aria-pressed='true']::after {
    background: var(--pearl);
    opacity: 1;
  }
  [aria-pressed='true'] span {
    color: inherit;
  }
  span {
    grid-column: 1 / 3;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--t-label);
    line-height: 17px;
    color: var(--on-shelf-2);
  }
  b {
    font-size: var(--t-figure);
    font-weight: 600;
    letter-spacing: -0.032em;
    line-height: 27px;
    white-space: nowrap;
  }
  .neg {
    color: var(--on-shelf-neg);
  }
  .end {
    align-self: end;
    white-space: nowrap;
  }
  small {
    font-size: var(--t-micro);
    line-height: 23px;
    color: var(--on-shelf-2);
  }
  @container room (max-width: 860px) {
    i {
      display: none;
    }
  }
</style>
