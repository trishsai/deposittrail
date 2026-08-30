<script lang="ts">
  import { fly } from 'svelte/transition';
  import { clear, toasts } from '../state/toast.svelte';
  import { reduced } from '../design/motion';
  import Icon from './Icon.svelte';
</script>

<div class="dock" role="status" aria-live="polite">
  {#if toasts.now}
    {const t = $derived(toasts.now)}
    {#key t.id}
      <div
        class={['toast', t.tone]}
        in:fly={{ y: reduced() ? 0 : 18, duration: 260 }}
        out:fly={{ y: reduced() ? 0 : 10, duration: 140 }}
      >
        <span>{t.text}</span>
        {#if t.undo}<button
            class="undo press"
            onclick={() => {
              void t.undo?.();
              clear();
            }}
          >
            Undo
          </button>{/if}
        <button class="x" aria-label="Dismiss" onclick={clear}><Icon name="x" size={16} /></button>
      </div>
    {/key}
  {/if}
</div>

<style>
  .dock {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 30px;
    display: grid;
    justify-items: center;
    z-index: 90;
    pointer-events: none;
  }
  /* A sheet's own buttons stay reachable under the message. */
  :global(:root:has([role='dialog'] footer)) .dock {
    bottom: 104px;
  }
  .toast {
    grid-area: 1/1;
    pointer-events: auto;
    display: flex;
    align-items: center;
    gap: 12px;
    height: 48px;
    padding: 0 8px 0 22px;
    border-radius: 99px;
    background: linear-gradient(170deg, var(--graphite), var(--graphite-2));
    color: var(--on-graphite);
    box-shadow: var(--sh-dark);
    font-weight: 560;
    max-width: min(720px, 90vw);
  }
  .problem {
    background: var(--st-urgent-bg);
    color: var(--st-urgent);
  }
  .undo {
    height: 34px;
    padding: 0 15px;
    border-radius: 99px;
    background: var(--pearl);
    color: var(--on-pearl);
    font-weight: 600;
  }
  .x {
    width: 32px;
    height: 32px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    opacity: 0.75;
  }
</style>
