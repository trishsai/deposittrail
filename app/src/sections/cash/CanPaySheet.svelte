<script lang="ts">
  import type { CanPay } from '../../lib/api/types';
  import { day, money, words } from '../../lib/format';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import CashRows from './CashRows.svelte';
  import { answers } from './answer';
  let { answer }: { answer: CanPay; close?: () => void } = $props();
</script>

<SheetFrame
  size="medium"
  title="{answers[answer.answer].label}: {money(answer.amount)} on {day(answer.date)}"
  sub={words(`${answer.text} ${answer.caveat}`)}
>
  {#snippet lead()}
    <dl>
      {#if answer.balance_before}<div>
          <dt>Balance before</dt>
          <dd class="num">{money(answer.balance_before)}</dd>
        </div>{/if}
      {#if answer.balance_after}<div>
          <dt>Right after</dt>
          <dd class="num">{money(answer.balance_after)}</dd>
        </div>{/if}
      {#if answer.lowest_after}<div>
          <dt>Lowest{answer.lowest_date ? `, ${day(answer.lowest_date)}` : ''}</dt>
          <dd class="num">{money(answer.lowest_after)}</dd>
        </div>{/if}
    </dl>
  {/snippet}
  <section class="well">
    <h2>What drives it</h2>
    <CashRows items={answer.items} />
  </section>
</SheetFrame>

<style>
  dl {
    display: flex;
    flex-wrap: wrap;
    gap: 34px;
    margin: 16px 0 0;
  }
  dt {
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  dd {
    margin: 0;
    font-size: var(--t-figure);
    font-weight: 600;
    letter-spacing: -0.025em;
  }
</style>
