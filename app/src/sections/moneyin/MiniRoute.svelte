<script lang="ts">
  // Four dots and three links: where this amount's route holds and where it breaks.
  import type { RouteLink, RouteStage } from '../../lib/api/types';
  import { broken } from '../../lib/ui/route';
  let { stages, links }: { stages: RouteStage[]; links: RouteLink[] } = $props();
  const x = (i: number) => 6 + i * 20;
</script>

<svg width="72" height="14" viewBox="0 0 72 14" aria-hidden="true">
  {#each links as l, i (i)}
    {#if broken(l)}
      <path class="cut" d="M{x(i) + 6.5} 11.5l7-9" />
    {:else}
      <path class={['ok', l.state === 'in_transit' && 'wait']} d="M{x(i) + 4} 7h12" />
    {/if}
  {/each}
  {#each stages as s, i (s.stage)}
    <circle class={{ hollow: !s.amount }} cx={x(i)} cy="7" r="3.5" />
  {/each}
</svg>

<style>
  svg {
    display: block;
  }
  path {
    stroke: var(--graphite);
    stroke-width: 1.8;
    fill: none;
    stroke-linecap: round;
  }
  .wait {
    stroke-dasharray: 2 3;
  }
  .cut {
    stroke: var(--st-unsure);
  }
  circle {
    fill: var(--graphite);
  }
  .hollow {
    fill: none;
    stroke: var(--graphite);
    stroke-width: 1.4;
  }
</style>
