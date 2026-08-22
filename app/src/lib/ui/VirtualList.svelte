<script lang="ts">
  // A keyboard list that only draws the rows in view. Arrows move, Enter opens, rows share one height.
  import type { Snippet } from 'svelte';
  import { edges } from '../design/edges';
  let {
    count,
    rowHeight,
    selected = $bindable(0),
    label,
    openOnClick = false,
    onopen,
    onend,
    row,
  }: {
    count: number;
    rowHeight: number;
    selected?: number;
    label: string;
    openOnClick?: boolean;
    onopen?: (i: number, el: HTMLElement) => void;
    onend?: () => void;
    row: Snippet<[number, boolean]>;
  } = $props();
  const uid = $props.id();
  let box: HTMLElement | undefined = $state(),
    top = $state(0),
    view = $state(400);
  const from = $derived(Math.max(0, Math.floor(top / rowHeight) - 4)),
    to = $derived(Math.min(count, Math.ceil((top + view) / rowHeight) + 4));
  $effect(() => {
    if (to > count - 20 && count) onend?.();
  });
  function reveal(i: number) {
    if (!box) return;
    const y = i * rowHeight;
    if (y < box.scrollTop) box.scrollTop = y;
    else if (y + rowHeight > box.scrollTop + view) box.scrollTop = y + rowHeight - view;
  }
  export function focus() {
    box?.focus({ preventScroll: true });
  }
  export function scrollToIndex(i: number) {
    reveal(i);
  }
  const el = (i: number) => box?.querySelector<HTMLElement>(`[data-i="${i}"]`) ?? box!;
  function key(e: KeyboardEvent) {
    const page = Math.max(1, Math.floor(view / rowHeight) - 1);
    const to =
      e.key === 'ArrowDown'
        ? selected + 1
        : e.key === 'ArrowUp'
          ? selected - 1
          : e.key === 'PageDown'
            ? selected + page
            : e.key === 'PageUp'
              ? selected - page
              : e.key === 'Home'
                ? 0
                : e.key === 'End'
                  ? count - 1
                  : null;
    if (to !== null) {
      e.preventDefault();
      selected = Math.max(0, Math.min(count - 1, to));
      reveal(selected);
    } else if ((e.key === 'Enter' || e.key === ' ') && count) {
      e.preventDefault();
      reveal(selected);
      onopen?.(selected, el(selected));
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
  class="vl"
  {@attach edges}
  bind:this={box}
  bind:clientHeight={view}
  onscroll={() => (top = box?.scrollTop ?? 0)}
  onkeydown={key}
  tabindex="0"
  role="listbox"
  aria-label={label}
  aria-activedescendant={count ? `${uid}-${selected}` : undefined}
>
  <div class="pad" role="presentation" style:height="{count * rowHeight}px">
    {#each Array.from({ length: to - from }, (_, n) => from + n) as i (i)}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        class="item"
        role="option"
        id="{uid}-{i}"
        tabindex="-1"
        data-i={i}
        aria-selected={i === selected}
        aria-setsize={count}
        aria-posinset={i + 1}
        style:height="{rowHeight}px"
        style:transform="translateY({i * rowHeight}px)"
        onclick={(e) => {
          const again = selected === i;
          selected = i;
          if (openOnClick || again) onopen?.(i, e.currentTarget);
        }}
      >
        {@render row(i, i === selected)}
      </div>
    {/each}
  </div>
</div>

<style>
  .vl {
    height: 100%;
    overflow: auto;
    contain: strict;
    border-radius: 20px;
    overscroll-behavior: contain;
  }
  .vl:focus-visible {
    outline-offset: -2px;
  }
  .pad {
    position: relative;
  }
  .item {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
    padding-bottom: 4px;
  }
</style>
