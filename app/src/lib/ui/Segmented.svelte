<script lang="ts">
  // One dark indicator glides between options; labels never move.
  let {
    options,
    value = $bindable(),
    label,
    size = 'm',
    onchange,
  }: {
    options: { id: string; label: string }[];
    value: string;
    label: string;
    size?: string;
    onchange?: (v: string) => void;
  } = $props();
  let els: HTMLElement[] = $state([]);
  let box = $state({ x: 0, w: 0 });
  let ready = $state(false);
  const i = $derived(options.findIndex((o) => o.id === value));
  $effect(() => {
    const e = els[i];
    if (!e) return;
    const set = () => (box = { x: e.offsetLeft, w: e.offsetWidth });
    set();
    const ro = new ResizeObserver(set);
    ro.observe(e);
    requestAnimationFrame(() => (ready = true));
    return () => ro.disconnect();
  });
  const pick = (n: number, focus = false) => {
    const o = options[n];
    if (!o) return;
    value = o.id;
    onchange?.(value);
    if (focus) els[n]?.focus();
  };
  const key = (e: KeyboardEvent) => {
    const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    pick((i + d + options.length) % options.length, true);
  };
</script>

<div class="seg {size}" role="radiogroup" aria-label={label} tabindex="-1" onkeydown={key}>
  {#each options as o, n (o.id)}<button
      bind:this={els[n]}
      role="radio"
      aria-checked={n === i}
      tabindex={n === i ? 0 : -1}
      onclick={() => pick(n)}
    >
      <span class="u">{o.label}</span>
    </button>{/each}
  <div
    class={['ind', ready && 'ready']}
    style:transform="translateX({box.x}px)"
    style:width="{box.w}px"
    aria-hidden="true"
  ></div>
</div>

<style>
  .seg {
    position: relative;
    display: inline-flex;
    gap: 6px;
    isolation: isolate;
  }
  button {
    position: relative;
    height: 36px;
    padding: 0 17px;
    border-radius: 99px;
    font-size: var(--t-label);
    font-weight: 520;
    color: var(--ink);
    background: var(--pearl);
    white-space: nowrap;
    transition: color var(--d-quick) ease;
  }
  .u {
    position: relative;
    z-index: 2;
    transition: color var(--d-quick) ease;
  }
  button[aria-checked='true'] .u {
    color: var(--on-graphite);
  }
  .ind {
    position: absolute;
    left: 0;
    top: 0;
    height: 100%;
    border-radius: 99px;
    background: linear-gradient(170deg, var(--graphite), var(--graphite-2));
    z-index: 1;
    pointer-events: none;
  }
  .ind.ready {
    transition:
      transform var(--d-move) var(--drawer),
      width var(--d-move) var(--drawer);
  }
  .s button {
    height: 30px;
    padding: 0 13px;
    font-size: var(--t-micro);
  }
</style>
