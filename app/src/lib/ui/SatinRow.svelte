<script lang="ts">
  import Icon from './Icon.svelte';
  let {
    tone = 'gold',
    icon,
    title,
    sub,
    figures = [],
    label,
    onopen,
  }: {
    /** `plain` is for rows past the third: satin is a highlight. */
    tone?: 'gold' | 'mist' | 'graphite' | 'plain';
    icon: string;
    title: string;
    /** A quiet second line. With it the title stays on one line. */
    sub?: string;
    figures?: { label: string; value: string }[];
    label: string;
    onopen?: (el: HTMLElement) => void;
  } = $props();
  let el: HTMLElement;
</script>

<button
  class={['row slab-row', tone, figures.length > 1 && 'twofig']}
  bind:this={el}
  onclick={() => onopen?.(el)}
  aria-label={label}
>
  <span class={['mat', tone !== 'plain' && `m-row-${tone}`]}></span>
  <span class="med m-metal"><Icon name={icon} size={18} w={1.8} /></span>
  {#if sub}<span class="two"><span class="t1">{title}</span><small>{sub}</small></span>{:else}<span class="t">
      {title}
    </span>{/if}
  <span class="fs">
    {#each figures as f}<span class="f"><small>{f.label}</small><b class="num">{f.value}</b></span>{/each}
  </span>
  <span class="go"><Icon name="open" size={16} w={1.7} /></span>
</button>

<style>
  .row {
    position: relative;
    isolation: isolate;
    display: grid;
    grid-template-columns: 38px minmax(0, 1fr) auto 38px;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 0 12px;
    border-radius: 99px;
    color: var(--on-mat);
    transition: transform var(--d-press) ease-out;
  }
  /* In a narrow column the name matters more than the second figure. */
  .row {
    gap: 10px;
  }
  .row:active {
    transform: scale(0.985);
  }
  .mat {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    z-index: -1;
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.45);
  }
  .plain {
    color: var(--ink);
  }
  .plain .mat {
    background: color-mix(in srgb, var(--pearl) 46%, transparent);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .graphite {
    color: #fafafa;
  }
  .graphite .mat {
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.13);
  }
  .med {
    width: 38px;
    height: 38px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    color: var(--on-mat);
    box-shadow:
      inset 0 0 0 1px rgba(255, 255, 255, 0.9),
      0 3px 8px -4px rgba(0, 0, 0, 0.35);
  }
  .t {
    font-weight: 560;
    font-size: var(--t-lead);
    line-height: 1.2;
    letter-spacing: -0.012em;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    text-wrap: balance;
  }
  .two {
    display: grid;
    min-width: 0;
  }
  .two > * {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .t1 {
    font-weight: 560;
    font-size: var(--t-lead);
    letter-spacing: -0.012em;
    line-height: 1.25;
  }
  .two small {
    font-size: var(--t-micro);
    opacity: 0.92;
    line-height: 1.35;
  }
  .fs {
    display: flex;
    gap: 14px;
  }
  .f {
    display: block;
    text-align: right;
  }
  .f small {
    display: block;
    font-size: var(--t-micro);
    opacity: 0.92;
    line-height: 1.3;
  }
  .f b {
    display: block;
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.024em;
    word-spacing: 0.04em;
    line-height: 1.25;
    white-space: nowrap;
  }
  .go {
    width: 38px;
    height: 38px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    color: var(--on-mat);
    background: linear-gradient(145deg, #fff 20%, #e4eef2 60%, #f7fbfc);
    box-shadow: var(--sh-orb);
  }
  .go :global(svg) {
    transition: transform var(--d-quick) var(--arrive);
  }
  @container (max-width:400px) {
    .twofig .f + .f {
      display: none;
    }
  }
  @media (hover: hover) {
    .row:hover .go :global(svg) {
      transform: translate(2px, -2px);
    }
  }
</style>
