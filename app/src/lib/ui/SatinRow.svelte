<script lang="ts">
  import Icon from './Icon.svelte';
  let {
    tone = 'gold',
    icon,
    title,
    figures = [],
    label,
    onopen,
  }: {
    tone?: 'gold' | 'mist' | 'graphite';
    icon: string;
    title: string;
    figures?: { label: string; value: string }[];
    label: string;
    onopen?: (el: HTMLElement) => void;
  } = $props();
  let el: HTMLElement;
</script>

<button class="row {tone}" bind:this={el} onclick={() => onopen?.(el)} aria-label={label}>
  <span class="mat m-row-{tone}"></span>
  <span class="med m-metal"><Icon name={icon} size={20} w={1.8} /></span>
  <span class="t">{title}</span>
  <span class="fs">
    {#each figures as f}<span class="f"><small>{f.label}</small><b class="num">{f.value}</b></span>{/each}
  </span>
  <span class="go"><Icon name="open" size={18} w={1.7} /></span>
</button>

<style>
  .row {
    position: relative;
    isolation: isolate;
    display: grid;
    grid-template-columns: 46px minmax(0, 1fr) auto 46px;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 0 16px 0 15px;
    border-radius: 99px;
    color: #1d1c19;
    transition: transform var(--d-press) ease-out;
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
  .graphite {
    color: #fafafa;
  }
  .graphite .mat {
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.13);
  }
  .med {
    width: 46px;
    height: 46px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    color: #161616;
    box-shadow:
      inset 0 0 0 1px rgba(255, 255, 255, 0.9),
      0 3px 8px -4px rgba(0, 0, 0, 0.35);
  }
  .t {
    font-weight: 560;
    font-size: 0.9375rem;
    line-height: 1.2;
    letter-spacing: -0.012em;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    text-wrap: balance;
  }
  .fs {
    display: flex;
    gap: 18px;
  }
  .f {
    display: block;
  }
  .f small {
    display: block;
    font-size: var(--t-micro);
    opacity: 0.72;
    line-height: 1.3;
  }
  .f b {
    display: block;
    font-size: 1.125rem;
    font-weight: 600;
    letter-spacing: -0.024em;
    word-spacing: 0.04em;
    line-height: 1.25;
    white-space: nowrap;
  }
  .go {
    width: 46px;
    height: 46px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    color: #141414;
    background: linear-gradient(145deg, #fff 20%, #e9e9f0 60%, #f8f8fb);
    box-shadow: var(--sh-orb);
  }
  .go :global(svg) {
    transition: transform var(--d-quick) var(--arrive);
  }
  @media (hover: hover) {
    .row:hover .go :global(svg) {
      transform: translate(2px, -2px);
    }
  }
</style>
