<script lang="ts">
  // A dispute opened from elsewhere in the app. The full casebook is one step away.
  import type { RecordRef } from '../../lib/api/types';
  import { money, words } from '../../lib/format';
  import { goto } from '../../lib/stage/navigate.svelte';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import { deadline, headline, howToGet, reasonText, statusText } from './words';

  let { ref, close }: { ref: RecordRef; close: () => void } = $props();
  const q = query('chargeback_get', () => (app.business ? { business_id: app.business.id, id: ref.id } : null));
  const c = $derived(q.data);
</script>

<SheetFrame
  ready={!!c || !!q.error}
  title={c ? headline(c.summary) : 'Dispute'}
  sub={c
    ? `${c.summary.processor_name} dispute of ${money(c.summary.amount)}: ${reasonText(c.summary.reason)}. ${statusText[c.summary.status]}. ${deadline(c.summary, app.business?.as_of_date ?? undefined)}`
    : ''}
>
  {#if c}<div class="well">
      {#each c?.checklist ?? [] as s (s.kind)}
        <div class="line">
          <span>
            {s.label}<small>{s.present ? words(s.items.map((i) => i.title).join(', ')) : howToGet[s.kind]}</small>
          </span>
          <b>{s.present ? 'Attached' : s.required ? 'Missing' : 'Optional'}</b>
        </div>
      {/each}
    </div>{/if}
  {#if q.error}<p class="problem" role="alert">{q.error.message}</p>{/if}
  {#snippet footer()}
    <Button
      tone="dark"
      onclick={() => {
        close();
        void goto('disp', { case: ref.id });
      }}
    >
      Work on this case
    </Button>
  {/snippet}
</SheetFrame>
