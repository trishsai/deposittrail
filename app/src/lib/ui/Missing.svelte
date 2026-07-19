<script lang="ts">
  // Shown wherever a figure cannot be computed. Says why, and what to import.
  import Icon from './Icon.svelte';
  import { goto } from '../stage/navigate.svelte';
  let { reason, needs = [], compact = false }: { reason: string; needs?: string[]; compact?: boolean } = $props();
</script>

<div class={['missing', compact && 'compact']}>
  <p>{reason}</p>
  {#if needs.length && !compact}<p class="needs">
      Import {needs.join(' or ').replace(/^An? /, (a) => a.toLowerCase())} to see it.
    </p>{/if}
  <button class="press" onclick={() => goto('records')}><Icon name="plus" size={15} w={2} />Import records</button>
</div>

<style>
  .missing {
    display: grid;
    justify-items: start;
    gap: 5px;
    color: var(--ink-2);
    font-size: var(--t-label);
    max-width: 34ch;
  }
  .needs {
    color: var(--ink-3);
  }
  button {
    margin-top: 5px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 14px 0 10px;
    border-radius: 99px;
    background: var(--pearl);
    color: var(--on-pearl);
    font-weight: 560;
  }
  .compact {
    gap: 0;
  }
  .compact button {
    height: 26px;
    margin-top: 3px;
    padding: 0 10px 0 7px;
    font-size: var(--t-micro);
  }
</style>
