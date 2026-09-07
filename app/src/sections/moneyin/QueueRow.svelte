<script lang="ts">
  // A review item: a satin pill, or a plain row in the long queue. Urgency is written out, never
  // only a colour. `columns` puts the amount and the date in their own columns.
  import type { ExceptionSummary } from '../../lib/api/types';
  import { day, money, words } from '../../lib/format';
  import Icon from '../../lib/ui/Icon.svelte';
  import { kinds, severity } from './cases';
  let {
    item,
    plain = false,
    columns = false,
  }: { item: ExceptionSummary; plain?: boolean; columns?: boolean } = $props();
  const s = $derived(severity[item.severity]);
  const snoozed = $derived(
    item.status === 'snoozed' && item.snooze_until ? `snoozed until ${day(item.snooze_until)}` : '',
  );
  const meta = $derived(
    (columns
      ? [kinds[item.kind].label, snoozed]
      : [s.label, item.cash_impact && money(item.cash_impact), item.due_date && `due ${day(item.due_date)}`, snoozed]
    )
      .filter(Boolean)
      .join(', '),
  );
</script>

<span class={['row', !(plain && columns) && 'slab-row', plain ? 'plain' : s.tone, columns && 'columns']}>
  {#if !(plain && columns)}<span class={['mat', !plain && `m-row-${s.tone}`]}></span>{/if}
  <span class="med m-metal"><Icon name={kinds[item.kind].icon} size={18} w={1.8} /></span>
  <span class="t">
    <b>{words(item.title)}</b>
    <small class="num">{meta}</small>
  </span>
  {#if columns}
    <span class="amt num">{item.cash_impact ? money(item.cash_impact) : ''}</span>
    <span class="due num">{item.due_date ? `Due ${day(item.due_date)}` : ''}</span>
  {/if}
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
    color: var(--on-mat);
    transition: transform var(--d-press) ease-out;
  }
  .columns {
    grid-template-columns: 36px minmax(0, 1fr) 108px 86px 30px;
    height: 60px;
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
  .plain .mat {
    background: color-mix(in srgb, var(--pearl) 46%, transparent);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .graphite {
    color: #fafafa;
  }
  .plain {
    color: var(--ink);
  }
  .med {
    width: 36px;
    height: 36px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    color: var(--on-mat);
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
    text-wrap: pretty;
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
  .amt,
  .due {
    text-align: right;
    font-size: var(--t-label);
    white-space: nowrap;
  }
  .amt {
    font-weight: 600;
  }
  .go {
    width: 30px;
    height: 30px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    color: var(--on-mat);
    background: linear-gradient(145deg, #fff 20%, #e4eef2 60%, #f7fbfc);
    box-shadow: var(--sh-orb);
  }
</style>
