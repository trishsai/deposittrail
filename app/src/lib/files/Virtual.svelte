<script lang="ts" generics="T">
  // A windowed list with arrow-key movement: only the rows in view are in the page.
  import { tick, type Snippet } from 'svelte';
  import { edges } from '../design/edges';
  let {
    items,
    height,
    label,
    row,
    key,
    active = $bindable(0),
    onopen,
    onend,
  }: {
    items: T[];
    height: number;
    label: string;
    row: Snippet<[T, number, boolean]>;
    key: (item: T) => string | number;
    active?: number;
    onopen?: (item: T, el: HTMLElement) => void;
    /** Called when the view comes near the last loaded row. */
    onend?: () => void;
  } = $props();

  let box: HTMLElement | undefined = $state(),
    top = $state(0),
    view = $state(400);
  const from = $derived(Math.max(0, Math.floor(top / height) - 6)),
    to = $derived(Math.min(items.length, Math.ceil((top + view) / height) + 6));
  $effect(() => {
    if (to > items.length - 30 && items.length) onend?.();
  });

  export async function reveal(index: number) {
    await tick();
    if (!box) return;
    box.scrollTop = Math.max(0, index * height - Math.max(0, view - height) / 2);
    active = index;
  }
  export function rewind() {
    if (box) box.scrollTop = 0;
    top = 0;
    active = 0;
  }

  async function keys(e: KeyboardEvent) {
    if ((e.target as HTMLElement).closest('input,select,textarea')) return;
    const page = Math.max(1, Math.floor(view / height) - 1);
    const steps: Record<string, number> = { ArrowDown: 1, ArrowUp: -1, PageDown: page, PageUp: -page };
    let next: number;
    if (e.key in steps) next = active + steps[e.key]!;
    else if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = items.length - 1;
    else return;
    e.preventDefault();
    active = Math.max(0, Math.min(items.length - 1, next));
    if (!box) return;
    if (active * height < box.scrollTop) box.scrollTop = active * height;
    else if ((active + 1) * height > box.scrollTop + view) box.scrollTop = (active + 1) * height - view;
    await tick();
    box.querySelector<HTMLElement>(`[data-i="${active}"] [data-open]`)?.focus({ preventScroll: true });
  }
  function enter(e: KeyboardEvent) {
    const el = (e.target as HTMLElement).closest<HTMLElement>('[data-i]');
    const item = el && items[Number(el.dataset.i)];
    if (e.key === 'Enter' && el && item && (e.target as HTMLElement).hasAttribute('data-open') && onopen) {
      e.preventDefault();
      onopen(item, el);
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
<div
  class="virtual"
  {@attach edges}
  bind:this={box}
  bind:clientHeight={view}
  onscroll={() => (top = box?.scrollTop ?? 0)}
  onkeydown={(e) => (void keys(e), enter(e))}
  role="list"
  aria-label={label}
  tabindex={items.length ? -1 : 0}
>
  <div class="pad" style:height="{items.length * height}px">
    {#each items.slice(from, to) as item, n (key(item))}
      <div
        class="slot"
        role="listitem"
        data-i={from + n}
        style:height="{height}px"
        style:transform="translateY({(from + n) * height}px)"
        onfocusin={() => (active = from + n)}
      >
        {@render row(item, from + n, from + n === active)}
      </div>
    {/each}
  </div>
</div>

<style>
  .virtual {
    height: 100%;
    overflow: auto;
    contain: strict;
    overscroll-behavior: contain;
  }
  .pad {
    position: relative;
  }
  .slot {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
  }
</style>
