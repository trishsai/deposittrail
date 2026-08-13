<script lang="ts">
  // Promises to pay, with the ways to close one. Every change can be undone.
  import { call } from '../../lib/api/client';
  import type { Promise as PayPromise, PromiseStatus } from '../../lib/api/types';
  import { openRef } from '../../lib/evidence/open';
  import { day, money } from '../../lib/format';
  import { app, changed } from '../../lib/state/app.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Pill from '../../lib/ui/Pill.svelte';
  import { promiseLook } from './promise';
  let { promises, names = {} }: { promises: PayPromise[]; names?: Record<number, string> } = $props();
  const business_id = app.business!.id;

  async function mark(p: PayPromise, status: PromiseStatus, quiet = false) {
    try {
      await call('promise_update', { business_id, promise_id: p.ref.id, status });
      changed();
      if (!quiet)
        say(`Promise marked ${promiseLook[status].label.toLowerCase()}.`, { undo: () => mark(p, p.status, true) });
    } catch (e) {
      problem(e);
    }
  }
</script>

<ul>
  {#each promises as p (p.ref.id)}{const l = $derived(promiseLook[p.status])}
    <li>
      <span class="t">
        <b>
          {names[p.customer_id] ? `${names[p.customer_id]}: ` : ''}{p.amount ? money(p.amount) : 'Payment'} by {day(
            p.promised_on,
          )}
        </b>
        {#if p.note}<small>{p.note}</small>{/if}
      </span>
      <Pill tone={l.tone} icon={l.icon} label={l.label} />
      <span class="a">
        {#if p.invoice_id}<Button
            size="s"
            tone="quiet"
            onclick={(e) => openRef(e.currentTarget, { kind: 'invoice', id: p.invoice_id! }, 'Invoice')}
          >
            Invoice
          </Button>{/if}
        {#if p.status === 'open'}
          <Button size="s" onclick={() => mark(p, 'kept')}>Kept</Button>
          <Button size="s" onclick={() => mark(p, 'broken')}>Missed</Button>
          <Button size="s" tone="quiet" onclick={() => mark(p, 'canceled')}>Withdraw</Button>
        {:else}<Button size="s" tone="quiet" onclick={() => mark(p, 'open')}>Reopen</Button>{/if}
      </span>
    </li>{/each}
</ul>

<style>
  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
    padding: 10px 0;
  }
  li + li {
    box-shadow: inset 0 1px 0 var(--line);
  }
  .t {
    flex: 1 1 220px;
    display: grid;
    line-height: 1.3;
  }
  .t b {
    font-weight: 560;
  }
  small {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .a {
    display: flex;
    gap: 4px;
    margin-left: auto;
  }
</style>
