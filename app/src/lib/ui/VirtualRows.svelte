<script lang="ts" generics="T">
  // Fixed-height rows; only those in view are in the page. One Tab stop; the arrows move between rows.
  import { tick } from 'svelte';
  import type { Snippet } from 'svelte';
  import { edges } from '../design/edges';
  import { rowFor, tabRow } from './rows';
  let {
    items,
    rowH,
    label,
    row,
    key,
    onend,
  }: {
    items: T[];
    rowH: number;
    label: string;
    row: Snippet<[T, number]>;
    key: (item: T) => string | number;
    onend?: () => void;
  } = $props();
  let box: HTMLElement | undefined = $state(),
    top = $state(0),
    view = $state(400),
    active = $state(0);
  const from = $derived(Math.max(0, Math.min(items.length, Math.floor(top / rowH)) - 5)),
    to = $derived(Math.min(items.length, Math.ceil((top + view) / rowH) + 5)),
    stop = $derived(tabRow(active, from, to, top, rowH));
  function scrolled() {
    top = box?.scrollTop ?? 0;
    if (to > items.length - 30) onend?.();
  }
  async function move(e: KeyboardEvent) {
    const next = box && rowFor(e, box, rowH, items.length);
    if (next == null) return;
    scrolled();
    await tick();
    box?.querySelector<HTMLElement>(`[data-i="${next}"] button`)?.focus();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="vl"
  {@attach edges}
  bind:this={box}
  bind:clientHeight={view}
  onscroll={scrolled}
  onkeydown={move}
  role="list"
  aria-label={label}
>
  <div style:height="{items.length * rowH}px" class="pad">
    {#each items.slice(from, to) as item, i (key(item))}<div
        class="vr"
        role="listitem"
        data-i={from + i}
        data-rest={from + i === stop ? undefined : ''}
        onfocusin={() => (active = from + i)}
        aria-setsize={items.length}
        aria-posinset={from + i + 1}
        style:height="{rowH}px"
        style:transform="translateY({(from + i) * rowH}px)"
      >
        {@render row(item, from + i)}
      </div>{/each}
  </div>
</div>

<style>
  .vl {
    height: 100%;
    overflow: auto;
    contain: strict;
    overscroll-behavior: contain;
  }
  .pad {
    position: relative;
  }
  .vr {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
  }
  .vr :global(button:focus-visible) {
    outline-offset: -2px;
  }
</style>
