<script lang="ts">
  // A record's state: always an icon and words, never colour alone.
  import type { StageState } from '../api/types';
  import Icon from './Icon.svelte';
  let { state, label }: { state: StageState; label?: string } = $props();
  const look: Record<StageState, [string, string, string]> = {
    matched: ['ok', 'check', 'Matched'],
    in_transit: ['wait', 'clock', 'On the way'],
    missing: ['late', 'gap', 'Missing'],
    uncertain: ['unsure', 'gap', 'Needs your call'],
    partial: ['unsure', 'gap', 'Partly explained'],
  };
  const v = $derived(look[state]);
</script>

<span class="st {v[0]}"><Icon name={v[1]} size={15} w={2} />{label ?? v[2]}</span>

<style>
  .st {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 12px 0 9px;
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
