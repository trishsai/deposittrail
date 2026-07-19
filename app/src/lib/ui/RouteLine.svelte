<script lang="ts">
  import type { RouteLink, RouteStage } from '../api/types';
  import Icon from './Icon.svelte';
  import { broken, cardWidth, centres, gapLabel } from './route';
  // The connection itself, drawn along the lip of the shelf.
  let {
    stages,
    links,
    focus,
    width,
    height,
  }: { stages: RouteStage[]; links: RouteLink[]; focus: number; width: number; height: number } = $props();
  const xs = $derived(centres(stages.length, links, cardWidth(links, width)).map((v) => v + width / 2));
  const segs = $derived(
    links.map((l, i) => {
      const text = gapLabel(l, stages[i + 1]);
      // One suggestion awaiting a decision breaks every link; say so once, at the end.
      const repeated = links.slice(i + 1).some((n, j) => broken(n) && gapLabel(n, stages[i + j + 2]) === text);
      return { l, a: xs[i] ?? 0, b: xs[i + 1] ?? 0, text: repeated ? '' : text };
    }),
  );
</script>

<div class="line" style:top="{height}px" aria-hidden="true">
  {#each segs as { l, a, b, text }, i (i)}
    {#if broken(l)}
      <i class="seg cut" style:left="{a}px" style:width="{(b - a) / 2 - 66}px"></i><i
        class="seg cut r"
        style:left="{(a + b) / 2 + 66}px"
        style:width="{(b - a) / 2 - 66}px"
      ></i>
      {#if text}<span class="gap" style:left="{(a + b) / 2}px"><Icon name="gap" size={15} w={2.2} />{text}</span>{/if}
    {:else}<i class={['seg', l.state === 'in_transit' && 'wait']} style:left="{a}px" style:width="{b - a}px"></i>{/if}
  {/each}
  {#each xs as x, i (i)}<b class={[i === focus && 'on', !stages[i]?.amount && 'void']} style:left="{x}px"></b>{/each}
</div>

<style>
  .line {
    position: absolute;
    left: 0;
    right: 0;
    height: 0;
    pointer-events: none;
  }
  .seg {
    position: absolute;
    top: -1px;
    height: 2px;
    background: var(--graphite);
    border-radius: 2px;
  }
  .seg.wait {
    background: repeating-linear-gradient(90deg, var(--graphite) 0 5px, transparent 5px 9px);
  }
  .seg.cut {
    background: linear-gradient(90deg, var(--graphite) 40%, transparent);
  }
  .seg.cut.r {
    background: linear-gradient(270deg, var(--graphite) 40%, transparent);
  }
  b {
    position: absolute;
    width: 12px;
    height: 12px;
    margin: -6px;
    border-radius: 50%;
    background: var(--graphite);
    box-shadow: 0 0 0 3px var(--shelf);
    transition: transform var(--d-move) var(--drawer);
  }
  b.on {
    transform: scale(1.25);
  }
  b.void {
    background: var(--shelf);
    box-shadow:
      inset 0 0 0 2px var(--graphite),
      0 0 0 3px var(--shelf);
  }
  .gap {
    position: absolute;
    transform: translate(-50%, -50%);
    display: flex;
    align-items: center;
    gap: 5px;
    height: 28px;
    padding: 0 12px 0 8px;
    border-radius: 99px;
    background: var(--st-unsure-bg);
    color: var(--st-unsure);
    font-size: var(--t-micro);
    font-weight: 600;
    white-space: nowrap;
    box-shadow:
      0 4px 12px -6px rgba(90, 70, 20, 0.45),
      inset 0 0 0 1px rgba(255, 255, 255, 0.55);
  }
  :global([data-theme='dark']) .gap {
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.08);
  }
</style>
