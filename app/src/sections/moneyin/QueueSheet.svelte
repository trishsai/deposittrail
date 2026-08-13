<script lang="ts">
  // The whole review queue, grouped by urgency, including what was snoozed, dismissed or resolved.
  import type { ExceptionStatus, ExceptionSummary, Severity } from '../../lib/api/types';
  import { openRef } from '../../lib/evidence/open';
  import { plural } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import { call } from '../../lib/api/client';
  import { problem } from '../../lib/state/toast.svelte';
  import { untrack } from 'svelte';
  import QueueRow from './QueueRow.svelte';
  let { close: _ }: { close: () => void } = $props();

  let status = $state<ExceptionStatus>('open');
  let extra = $state.raw<ExceptionSummary[]>([]),
    cursor = $state<string | null>(null),
    busy = $state(false);
  const q = query('exceptions_list', () => ({ business_id: app.business!.id, status, page: { limit: 200 } }));
  $effect(() => {
    const d = q.data;
    untrack(() => {
      extra = [];
      cursor = d?.next_cursor ?? null;
    });
  });
  const rows = $derived([...(q.data?.rows ?? []), ...extra]);
  const titles: [Severity, string][] = [
    ['urgent', 'Urgent'],
    ['soon', 'This week'],
    ['watch', 'Keep an eye on'],
  ];
  const groups = $derived(
    titles
      .map(([id, title]) => ({ id, title, rows: rows.filter((r) => r.severity === id) }))
      .filter((g) => g.rows.length),
  );
  // The first three urgent items keep the satin row; the rest are calm.
  const loud = $derived(
    new Set(
      rows
        .filter((r) => r.severity === 'urgent')
        .slice(0, 3)
        .map((r) => r.id),
    ),
  );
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
  function arrows(e: KeyboardEvent) {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    const all = [...(e.currentTarget as HTMLElement).querySelectorAll<HTMLElement>('button.item')];
    const next = all[all.indexOf(document.activeElement as HTMLElement) + (e.key === 'ArrowDown' ? 1 : -1)];
    if (!next) return;
    e.preventDefault();
    next.focus();
  }
  const empty: Record<ExceptionStatus, string> = {
    open: 'Nothing needs a decision right now.',
    snoozed: 'Nothing is snoozed.',
    dismissed: 'Nothing has been dismissed.',
    resolved: 'Nothing has been resolved yet.',
  };
</script>

<SheetFrame
  title="Review queue"
  sub="{q.data ? plural(q.data.total_count, 'item') : 'Loading'}, most urgent first."
  ready={!!q.data || !!q.error}
  fill
>
  {#snippet lead()}
    <div class="pick">
      <Segmented
        label="Which items"
        options={[
          { id: 'open', label: 'Open' },
          { id: 'snoozed', label: 'Snoozed' },
          { id: 'dismissed', label: 'Dismissed' },
          { id: 'resolved', label: 'Resolved' },
        ]}
        bind:value={status}
      />
    </div>
  {/snippet}
  {#if q.error}<p class="note" role="alert">{q.error.message}</p>
  {:else if q.data && !rows.length}<p class="note empty">{empty[status]}</p>
  {:else}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="groups" onkeydown={arrows}>
      {#each groups as g (g.id)}
        <section>
          <h2>{g.title} <span class="num">{g.rows.length}{cursor ? ' or more' : ''}</span></h2>
          <ul>
            {#each g.rows as r (r.id)}
              <li class={{ loud: loud.has(r.id) }}>
                <button class="item" onclick={(e) => openRef(e.currentTarget, r.ref, r.title)}>
                  <QueueRow item={r} plain={!loud.has(r.id)} columns />
                </button>
              </li>
            {/each}
          </ul>
        </section>
      {/each}
      {#if cursor}<div class="more"><Button {busy} onclick={more}>Show more</Button></div>{/if}
    </div>
  {/if}
</SheetFrame>

<style>
  .pick {
    margin-top: 14px;
  }
  .empty {
    padding: 12px 18px;
  }
  .groups {
    padding: 0 6px 6px;
  }
  h2 {
    position: sticky;
    top: -12px;
    z-index: 1;
    background: var(--sheet);
    padding: 12px 12px 6px;
  }
  .groups h2 {
    margin: 0;
  }
  h2 span {
    color: var(--ink-3);
    font-weight: 500;
    margin-left: 6px;
  }
  li {
    position: relative;
    content-visibility: auto;
    contain-intrinsic-size: auto 62px;
    padding: 1px 0;
  }
  .item {
    display: block;
    width: 100%;
    text-align: left;
    border-radius: 26px;
  }
  .item:focus-visible {
    outline-offset: -2px;
  }
  .loud {
    padding: 3px 0;
  }
  li:not(.loud) + li:not(.loud)::before {
    content: '';
    position: absolute;
    left: 58px;
    right: 12px;
    top: 0;
    height: 1px;
    background: var(--line);
  }
  @media (hover: hover) {
    li:not(.loud) .item:hover {
      background: var(--well);
    }
    li:hover::before,
    li:hover + li::before {
      opacity: 0;
    }
  }
  .more {
    display: flex;
    justify-content: center;
    padding-top: 10px;
  }
</style>
