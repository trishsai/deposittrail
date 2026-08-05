<script lang="ts">
  // Known, needed, canceled or investigate, in one tap. The app records it; it cancels nothing.
  import type { RecurringSummary } from '../../lib/api/types';
  import Icon from '../../lib/ui/Icon.svelte';
  import { classify, marks } from './words';
  let { series, onpick }: { series: RecurringSummary; onpick?: () => void } = $props();
</script>

<div class="marks" role="group" aria-label="Your call on {series.name}">
  {#each marks as m (m.id)}<button
      class="press"
      aria-pressed={series.classification === m.id}
      title={m.id === 'canceled' ? 'Record that you canceled it. Cancel with the provider yourself.' : undefined}
      onclick={() => {
        void classify(series, m.id);
        onpick?.();
      }}
    >
      {#if series.classification === m.id}<Icon name="check" size={13} w={2.4} />{/if}{m.label}
    </button>{/each}
</div>

<style>
  .marks {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  button {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 28px;
    padding: 0 11px;
    border-radius: 99px;
    background: var(--pearl);
    color: var(--on-pearl);
    font-size: var(--t-micro);
    font-weight: 560;
    box-shadow: inset 0 0 0 1px var(--line);
  }
  button[aria-pressed='true'] {
    background: linear-gradient(170deg, var(--graphite), var(--graphite-2));
    color: var(--on-graphite);
  }
</style>
