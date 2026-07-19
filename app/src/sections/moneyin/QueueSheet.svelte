<script lang="ts">
  // The whole review queue, including what was snoozed, dismissed or resolved.
  import type { ExceptionStatus, ExceptionSummary } from '../../lib/api/types';
  import { openRef } from '../../lib/evidence/open';
  import { plural } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import VirtualList from '../../lib/ui/VirtualList.svelte';
  import { call } from '../../lib/api/client';
  import { problem } from '../../lib/state/toast.svelte';
  import { untrack } from 'svelte';
  import QueueRow from './QueueRow.svelte';
  let { close: _ }: { close: () => void } = $props();

  let status = $state<ExceptionStatus>('open');
  let extra = $state.raw<ExceptionSummary[]>([]),
    cursor = $state<string | null>(null),
    at = $state(0);
  const q = query('exceptions_list', () => ({ business_id: app.business!.id, status, page: { limit: 200 } }));
  $effect(() => {
    const d = q.data;
    untrack(() => {
      extra = [];
      cursor = d?.next_cursor ?? null;
    });
  });
  const rows = $derived([...(q.data?.rows ?? []), ...extra]);
  let busy = false;
  async function more() {
    if (!cursor || busy) return;
    busy = true;
    try {
      const r = await call('exceptions_list', { business_id: app.business!.id, status, page: { cursor, limit: 200 } });
      extra = [...extra, ...r.rows];
      cursor = r.next_cursor;
    } catch (e) {
      problem(e);
    } finally {
      busy = false;
    }
  }
  const empty: Record<ExceptionStatus, string> = {
    open: 'Nothing needs a decision right now.',
    snoozed: 'Nothing is snoozed.',
    dismissed: 'Nothing has been dismissed.',
    resolved: 'Nothing has been resolved yet.',
  };
</script>

<div class="qs">
  <Panel class="lead" r={40} fill="var(--satin)" edge="var(--ring-soft)">
    <h1>Review queue</h1>
    <p>{q.data ? plural(q.data.total_count, 'item') : ''}, most urgent first.</p>
    <Segmented
      label="Which items"
      options={[
        { id: 'open', label: 'Open' },
        { id: 'snoozed', label: 'Snoozed' },
        { id: 'dismissed', label: 'Dismissed' },
        { id: 'resolved', label: 'Resolved' },
      ]}
      bind:value={status}
      onchange={() => (at = 0)}
    />
  </Panel>
  <div class="list">
    {#if q.error}<p class="note" role="alert">{q.error.message}</p>
    {:else if q.data && !rows.length}<p class="note">{empty[status]}</p>
    {:else}
      <VirtualList
        count={rows.length}
        rowHeight={70}
        bind:selected={at}
        openOnClick
        label="Review items. Press Enter to open one."
        onopen={(i, el) => void openRef(el, rows[i]!.ref, rows[i]!.title)}
        onend={more}
      >
        {#snippet row(i: number)}<QueueRow item={rows[i]!} />{/snippet}
      </VirtualList>
    {/if}
  </div>
</div>

<style>
  .qs {
    height: 100%;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    gap: 12px;
    padding: 12px 14px 14px 12px;
  }
  .qs :global(.lead) {
    padding: 26px 84px 22px 30px;
  }
  h1 {
    font-size: 1.875rem;
    font-weight: 600;
    letter-spacing: -0.033em;
    line-height: 1.1;
  }
  p {
    color: var(--ink-2);
    margin: 6px 0 14px;
  }
  .list {
    min-height: 0;
    padding: 0 8px;
  }
  .note {
    padding: 16px 22px;
    color: var(--ink-2);
  }
</style>
