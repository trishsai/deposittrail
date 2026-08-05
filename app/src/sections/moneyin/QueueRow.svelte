<script lang="ts">
  // A review item as a satin pill. Urgency is written out, never only a colour.
  import type { ExceptionSummary } from '../../lib/api/types';
  import { day, money } from '../../lib/format';
  import Icon from '../../lib/ui/Icon.svelte';
  import { kinds, severity } from './cases';
  let { item, plain = false }: { item: ExceptionSummary; plain?: boolean } = $props();
  const s = $derived(severity[item.severity]);
  const facts = $derived(
    [
      s.label,
      item.cash_impact && money(item.cash_impact),
      item.due_date && `due ${day(item.due_date)}`,
      item.status === 'snoozed' && item.snooze_until && `until ${day(item.snooze_until)}`,
    ]
      .filter(Boolean)
      .join(', '),
  );
</script>

<span class={['row', plain ? 'plain' : s.tone]}>
  <span class={['mat', !plain && `m-row-${s.tone}`]}></span>
  <span class="med m-metal"><Icon name={kinds[item.kind].icon} size={18} w={1.8} /></span>
  <span class="t">
    <b>{item.title}</b>
    <small class="num">{facts}</small>
  </span>
  <span class="go"><Icon name="open" size={15} w={1.8} /></span>
</span>

<style>
  .row {
    position: relative;
    isolation: isolate;
    display: grid;
    grid-template-columns: 36px minmax(0, 1fr) 30px;
    align-items: center;
    gap: 11px;
    height: 100%;
    padding: 0 12px 0 11px;
    border-radius: 26px;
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
  .plain {
    color: var(--ink);
  }
  .plain .mat {
    background: color-mix(in srgb, var(--pearl) 46%, transparent);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .graphite {
    color: #fafafa;
  }
  .med {
    width: 36px;
    height: 36px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    color: #161616;
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.9);
  }
  .t {
    min-width: 0;
    display: grid;
    gap: 2px;
  }
  b {
    font-weight: 560;
    font-size: var(--t-label);
    line-height: 1.25;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  small {
    font-size: var(--t-micro);
    opacity: 0.78;
    line-height: 1.3;
  }
  .go {
    width: 30px;
    height: 30px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    color: #141414;
    background: linear-gradient(145deg, #fff 20%, #e9e9f0 60%, #f8f8fb);
    box-shadow: var(--sh-orb);
  }
</style>
