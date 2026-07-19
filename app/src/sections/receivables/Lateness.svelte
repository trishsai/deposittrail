<script lang="ts">
  // How late a customer usually pays: the spread of paid invoices with the middle one marked.
  import type { PaymentPattern } from '../../lib/api/types';
  let { pattern, words = true }: { pattern: PaymentPattern | null; words?: boolean } = $props();
  const top = $derived(Math.max(30, pattern?.worst_days_after_due ?? 0));
  const x = (d: number) => (Math.max(0, d) / top) * 100;
  const text = $derived(
    !pattern
      ? 'No habit yet'
      : pattern.median_days_after_due > 0
        ? `About ${pattern.median_days_after_due} ${pattern.median_days_after_due === 1 ? 'day' : 'days'} late`
        : 'Usually on time',
  );
</script>

<span class="lt" title={pattern ? `${pattern.description}` : 'Fewer than three paid invoices'}>
  <span class={['strip', !pattern && 'none']} aria-hidden="true">
    {#if pattern}<i
        class="range"
        style:left="{x(pattern.best_days_after_due)}%"
        style:width="{Math.max(3, x(pattern.worst_days_after_due) - x(pattern.best_days_after_due))}%"
      ></i><i class="mid" style:left="{x(pattern.median_days_after_due)}%"></i>{/if}
  </span>
  {#if words}<small>{text}</small>{:else}<span class="vh">{text}</span>{/if}
</span>

<style>
  .lt {
    display: grid;
    gap: 3px;
    min-width: 0;
  }
  .strip {
    position: relative;
    height: 12px;
    background: repeating-linear-gradient(90deg, var(--bar-2) 0 1.4px, transparent 1.4px 5px);
  }
  .none {
    opacity: 0.45;
  }
  i {
    position: absolute;
  }
  .range {
    top: 2px;
    bottom: 2px;
    background: repeating-linear-gradient(90deg, var(--bar-on) 0 1.4px, transparent 1.4px 3px);
  }
  .mid {
    top: -1px;
    bottom: -1px;
    width: 3px;
    margin-left: -1.5px;
    border-radius: 2px;
    background: var(--graphite);
  }
  small {
    font-size: var(--t-micro);
    color: var(--ink-3);
    line-height: 1.2;
  }
</style>
