<script lang="ts">
  // What happened to one row: always an icon and words, never colour alone.
  import type { RowOutcome } from '../api/types';
  import Icon from '../ui/Icon.svelte';
  import { outcomes } from './labels';
  let { outcome, label }: { outcome: RowOutcome; label?: string } = $props();
  const look = $derived(outcomes[outcome]);
</script>

<span class="o {look.tone}"><Icon name={look.icon} size={13} w={2.2} />{label ?? look.label}</span>

<style>
  .o {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 26px;
    padding: 0 10px 0 8px;
    border-radius: 99px;
    font-size: var(--t-micro);
    font-weight: 600;
    white-space: nowrap;
  }
  .ok {
    background: var(--st-ok-bg);
    color: var(--st-ok);
  }
  .wait {
    background: var(--st-wait-bg);
    color: var(--st-wait);
  }
  .unsure {
    background: var(--st-unsure-bg);
    color: var(--st-unsure);
  }
  .late {
    background: var(--st-late-bg);
    color: var(--st-late);
  }
</style>
