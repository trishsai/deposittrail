<script lang="ts">
  // Separate some records of one deposit into their own match.
  import { call } from '../../lib/api/client';
  import type { ArithmeticLine, MemberInput, RouteDetail } from '../../lib/api/types';
  import { money } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import { matchDecision } from './decisions';
  let { d, lines, onclose }: { d: RouteDetail; lines: ArithmeticLine[]; onclose: () => void } = $props();
  const business_id = app.business!.id;
  let apart = $state<number[]>([]),
    busy = $state(false);
  const valid = $derived(apart.length > 0 && apart.length < lines.length);
  const member = (l: ArithmeticLine): MemberInput => ({ ref: l.ref!, role: 'source', amount: l.amount });
  async function split() {
    busy = true;
    const parts = [
      { members: lines.filter((_, i) => apart.includes(i)).map(member) },
      { members: lines.filter((_, i) => !apart.includes(i)).map(member) },
    ];
    const r = await matchDecision(
      business_id,
      () => call('match_split', { business_id, match_group_id: d.match_group_id!, parts }),
      'Split into two matches.',
    );
    busy = false;
    if (r) onclose();
  }
</script>

<fieldset>
  <legend>Tick what belongs in a match of its own</legend>
  {#each lines as l, i (i)}
    <label>
      <input type="checkbox" value={i} bind:group={apart} /><span>{l.label}</span><b class="num">{money(l.amount)}</b>
    </label>
  {/each}
  <p>Both parts stay on the same bank line and are recorded as confirmed by you. You can undo it.</p>
  <div>
    <Button size="s" tone="dark" disabled={!valid} {busy} onclick={split}>Split into two matches</Button>
    <Button size="s" onclick={onclose}>Keep as one</Button>
  </div>
</fieldset>

<style>
  fieldset {
    border: 0;
    margin: 0;
    padding: 16px 18px;
    border-radius: 24px;
    background: var(--sheet-2);
    display: grid;
    gap: 7px;
  }
  legend {
    float: left;
    font-weight: 600;
    padding: 0;
    margin-bottom: 4px;
  }
  label {
    clear: both;
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 10px;
    align-items: center;
    min-height: 34px;
    font-size: var(--t-label);
  }
  input {
    accent-color: var(--graphite);
    width: 17px;
    height: 17px;
  }
  p {
    font-size: var(--t-micro);
    color: var(--ink-3);
  }
  div {
    display: flex;
    gap: 7px;
  }
</style>
