<script lang="ts">
  // A status for bills, invoices and estimates: always an icon and words, never colour alone.
  import Icon from './Icon.svelte';
  let { tone, icon, label }: { tone: 'ok' | 'wait' | 'unsure' | 'late'; icon: string; label: string } = $props();
</script>

<span class="pill {tone}"><Icon name={icon} size={14} w={2} />{label}</span>

<style>
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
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
