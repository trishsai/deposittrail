<script lang="ts">
  import Icon from './Icon.svelte';
  let { icon = 'open', label, size = 52, tone = 'pearl', iconSize, ...rest }: any = $props();
</script>

<button class="orb {tone}" style:--o="{size}px" aria-label={label} title={label} {...rest}>
  <Icon name={icon} size={iconSize ?? Math.round(size * 0.42)} w={size < 40 ? 1.9 : 1.6} />
</button>

<style>
  .orb {
    width: var(--o);
    height: var(--o);
    border-radius: 50%;
    display: grid;
    place-items: center;
    flex: none;
    transition:
      transform var(--d-press) ease-out,
      box-shadow var(--d-quick) ease;
  }
  .orb :global(svg) {
    transition: transform var(--d-quick) var(--arrive);
  }
  .pearl {
    background: var(--orb-pearl);
    color: var(--on-pearl);
    box-shadow: var(--sh-orb);
  }
  .dark {
    background: linear-gradient(160deg, var(--graphite), var(--graphite-2));
    color: var(--on-graphite);
    box-shadow: var(--sh-dark);
  }
  .flat {
    background: var(--pearl);
    color: var(--on-pearl);
  }
  .orb:active {
    transform: scale(0.94);
  }
  @media (hover: hover) {
    .orb:hover :global(svg) {
      transform: translate(1.5px, -1.5px);
    }
    .flat:hover :global(svg) {
      transform: none;
    }
  }
</style>
