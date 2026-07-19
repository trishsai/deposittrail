<script lang="ts" generics="T">
  // Fixed-height rows; only those in view are in the page. Up and Down move between rows.
  import { tick } from 'svelte';
  import type { Snippet } from 'svelte';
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
    view = $state(400);
  const more = $derived(top + view < items.length * rowH - 4);
  const from = $derived(Math.max(0, Math.min(items.length, Math.floor(top / rowH)) - 5)),
    to = $derived(Math.min(items.length, Math.ceil((top + view) / rowH) + 5));
  function scrolled() {
    top = box?.scrollTop ?? 0;
    if (to > items.length - 30) onend?.();
  }
  async function move(e: KeyboardEvent) {
    const d = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    const at = (e.target as HTMLElement).closest<HTMLElement>('[data-i]');
    if (!d || !at || !box) return;
    e.preventDefault();
    const next = Math.max(0, Math.min(items.length - 1, Number(at.dataset.i) + d));
    if (next * rowH < box.scrollTop) box.scrollTop = next * rowH;
    else if ((next + 1) * rowH > box.scrollTop + view) box.scrollTop = (next + 1) * rowH - view;
    scrolled();
    await tick();
    box.querySelector<HTMLElement>(`[data-i="${next}"] button`)?.focus();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class={['vl', more && 'more']}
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
  .more {
    mask-image: linear-gradient(#000 calc(100% - 26px), transparent);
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
