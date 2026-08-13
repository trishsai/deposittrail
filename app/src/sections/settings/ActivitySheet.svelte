<script lang="ts">
  // What was changed and when, newest first. The log is append only.
  import { onMount } from 'svelte';
  import { call } from '../../lib/api/client';
  import type { AuditEntry } from '../../lib/api/types';
  import { app } from '../../lib/state/app.svelte';
  import { problem } from '../../lib/state/toast.svelte';
  import { stamp } from '../../lib/format';
  import Button from '../../lib/ui/Button.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import { actionWords } from './words';

  let rows = $state.raw<AuditEntry[]>([]),
    next = $state<string | null>(null),
    loading = $state(true);
  async function more() {
    loading = true;
    try {
      const page = await call('audit_list', { business_id: app.business!.id, page: { limit: 100, cursor: next } });
      rows = [...rows, ...page.rows];
      next = page.next_cursor;
    } catch (e) {
      problem(e);
    }
    loading = false;
  }
  onMount(more);
</script>

<SheetFrame
  size="medium"
  ready={!loading || rows.length > 0}
  title="Activity log"
  sub="Every change made on this computer, newest first."
>
  {#if !loading && !rows.length}<p class="note">Nothing has been changed yet.</p>{/if}
  <ul class="well">
    {#each rows as r (r.id)}
      <li>
        <b>{actionWords(r.action)}</b>
        <span class="num"><i>{r.actor === 'owner' ? 'You' : r.actor}</i>{stamp(r.at)}</span>
      </li>
    {/each}
  </ul>
  {#if next}<div><Button busy={loading} onclick={more}>Show more</Button></div>{/if}
</SheetFrame>

<style>
  li {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 2px 16px;
    padding: 10px 0;
    content-visibility: auto;
    contain-intrinsic-size: auto 41px;
  }
  li + li {
    box-shadow: inset 0 1px 0 var(--line);
  }
  i {
    font-style: normal;
    margin-right: 14px;
  }
  b {
    font-weight: 540;
  }
  span {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
</style>
