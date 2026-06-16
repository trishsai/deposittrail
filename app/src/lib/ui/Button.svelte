<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';
  // One dark action per surface. Everything else is pearl or quiet.
  let {
    tone = 'pearl',
    size = 'm',
    icon,
    busy = false,
    children,
    ...rest
  }: HTMLButtonAttributes & {
    tone?: 'dark' | 'pearl' | 'quiet';
    size?: 's' | 'm';
    icon?: string;
    busy?: boolean;
    children: Snippet;
  } = $props();
</script>

<button
  type="button"
  {...rest}
  disabled={rest.disabled || busy}
  aria-busy={busy}
  class={['btn', tone, size, rest.class]}
>
  {#if icon}<Icon name={icon} size={size === 's' ? 15 : 17} />{/if}{@render children()}
</button>

<style>
  .btn {
    height: 40px;
    padding: 0 19px;
    border-radius: 99px;
    font-weight: 540;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    white-space: nowrap;
    transition:
      transform var(--d-press) ease-out,
      opacity var(--d-quick) ease;
  }
  .btn:active {
    transform: scale(0.965);
  }
  .s {
    height: 36px;
    padding: 0 17px;
    font-size: var(--t-label);
  }
  .pearl {
    background: var(--pearl);
    color: var(--on-pearl);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .dark {
    background: linear-gradient(170deg, var(--graphite), var(--graphite-2));
    color: var(--on-graphite);
  }
  .quiet {
    color: var(--ink-2);
    padding: 0 12px;
  }
  .btn:disabled {
    opacity: 0.5;
  }
</style>
