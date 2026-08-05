<script lang="ts">
  import Icon from './Icon.svelte';
  import Mark from './Mark.svelte';
  import { sections as all } from '../stage/sections';
  let {
    active,
    business = 'Your business',
    onselect,
    onwarm,
  }: { active: string; business?: string; onselect: (id: string) => void; onwarm?: (id: string) => void } = $props();
  type It = (typeof all)[number];
  const a = all.slice(0, 4),
    b = all.slice(4, 8),
    foot = all.slice(8);
  let els: Record<string, HTMLElement> = $state({}),
    host: HTMLElement,
    y = $state(0),
    s = $state(1),
    ready = $state(false);
  $effect(() => {
    const e = els[active];
    if (!e) return;
    const set = () => {
      const r = e.getBoundingClientRect(),
        h = host.getBoundingClientRect(),
        k = h.width / host.offsetWidth || 1;
      y = (r.top - h.top) / k;
      s = r.width / k;
    };
    set();
    const ro = new ResizeObserver(set);
    ro.observe(host);
    requestAnimationFrame(() => (ready = true));
    return () => ro.disconnect();
  });
  const key = (e: KeyboardEvent) => {
    const i = all.findIndex((x) => x.id === (document.activeElement as HTMLElement)?.dataset.id);
    const d = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (!d || i < 0) return;
    e.preventDefault();
    els[all[(i + d + all.length) % all.length]!.id]?.focus();
  };
</script>

{#snippet item(it: It, small = false)}<button
    bind:this={els[it.id]}
    data-id={it.id}
    class={['n', small && 'small', active === it.id && 'on']}
    aria-label={it.label}
    aria-current={active === it.id ? 'page' : undefined}
    onpointerenter={() => onwarm?.(it.id)}
    onfocus={() => onwarm?.(it.id)}
    onclick={() => onselect(it.id)}
  >
    <Icon name={it.icon} size={small ? 19 : 21} /><span class="tip">{it.label}</span>
  </button>{/snippet}
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<nav class="rail" bind:this={host} aria-label="Sections" onkeydown={key}>
  <div
    class={['ind', ready && 'ready']}
    style:transform="translate(-50%,{y}px)"
    style:width="{s}px"
    style:height="{s}px"
  ></div>
  <div class="cap">
    {#each a as it}{@render item(it)}{/each}
  </div>
  <div class="cap two">
    {#each b as it}{@render item(it)}{/each}
    <div class="who" title={business}><Mark size={20} /><b>{business}</b></div>
  </div>
  <div class="foot">
    {#each foot as it}{@render item(it, true)}{/each}
  </div>
</nav>

<style>
  .rail {
    /* Above section content, so a tooltip is never hidden by a tile. */
    position: relative;
    z-index: 5;
    display: flex;
    flex-direction: column;
    align-items: center;
    height: 100%;
    width: var(--rail);
    isolation: isolate;
    /* Keeps the hover labels above the stage. */
    position: relative;
    z-index: 10;
  }
  .cap {
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding: 8px;
    border-radius: 99px;
    background: var(--track);
    box-shadow: 0 0 0 8px var(--ring);
  }
  .two {
    margin-top: 14px;
  }
  .n {
    position: relative;
    width: var(--orb);
    height: var(--orb);
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--pearl);
    color: var(--on-pearl);
    transition:
      transform var(--d-press) ease-out,
      color var(--d-quick) ease;
  }
  .n:active {
    transform: scale(0.94);
  }
  .small {
    width: var(--orb-s);
    height: var(--orb-s);
  }
  .n :global(svg) {
    position: relative;
    z-index: 3;
  }
  .n.on {
    color: var(--on-graphite);
  }
  .ind {
    position: absolute;
    left: 50%;
    top: 0;
    border-radius: 50%;
    background: linear-gradient(160deg, var(--graphite), var(--graphite-2));
    box-shadow: var(--sh-dark);
    z-index: 2;
    pointer-events: none;
  }
  .ind.ready {
    transition:
      transform var(--d-move) var(--drawer),
      width var(--d-move) var(--drawer),
      height var(--d-move) var(--drawer);
  }
  .n :global(svg) {
    z-index: 3;
  }
  .who {
    text-align: center;
    padding: 9px 0 12px;
    color: var(--ink);
    display: grid;
    justify-items: center;
    gap: 1px;
    max-width: calc(var(--orb) + 14px);
    margin-inline: -7px;
  }
  .who b {
    font-size: 10.5px;
    line-height: 1.2;
    font-weight: 620;
    letter-spacing: -0.01em;
    margin-top: 5px;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow-wrap: anywhere;
    overflow: hidden;
  }
  .foot {
    margin-top: auto;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 6px;
    border-radius: 99px;
    background: var(--ring);
    margin-bottom: 8px;
  }
  .tip {
    position: absolute;
    left: calc(100% + 14px);
    top: 50%;
    transform: translate(-4px, -50%);
    background: var(--graphite);
    color: var(--on-graphite);
    font-size: var(--t-micro);
    font-weight: 540;
    line-height: 26px;
    padding: 0 11px;
    border-radius: 99px;
    white-space: nowrap;
    opacity: 0;
    pointer-events: none;
    transition:
      opacity 120ms ease,
      transform 120ms ease;
    z-index: 50;
  }
  .n:hover .tip,
  .n:focus-visible .tip {
    opacity: 1;
    transform: translate(0, -50%);
  }
  @media (max-height: 810px) {
    .rail {
      --orb: 46px;
      --orb-s: 36px;
    }
    .cap {
      gap: 5px;
      padding: 7px;
    }
  }
  @media (max-height: 740px) {
    .who b {
      display: none;
    }
    .rail {
      --orb: 44px;
      --orb-s: 34px;
    }
    .who {
      padding: 6px 0 8px;
    }
  }
</style>
