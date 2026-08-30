<script lang="ts">
  // Attach evidence from records already imported, or from a file.
  import { call } from '../../lib/api/client';
  import type { EvidenceKind, EvidenceRow, ImportSource, RecordRef, RefKind, SearchHit } from '../../lib/api/types';
  import { day, money } from '../../lib/format';
  import { app, changed } from '../../lib/state/app.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import FilePick from '../../lib/ui/FilePick.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import { howToGet } from './words';

  let {
    caseId,
    kind,
    label,
    related,
    close,
  }: { caseId: number; kind: EvidenceKind; label: string; related: EvidenceRow[]; close: () => void } = $props();

  // The records that can stand as evidence. A fee or the dispute itself proves nothing.
  const evidence: RefKind[] = [
    'sale',
    'invoice',
    'customer_payment',
    'bank_transaction',
    'balance_entry',
    'payout',
    'refund',
    'source_file',
  ];
  const linked = $derived(related.filter((r) => evidence.includes(r.ref.kind)));

  let text = $state(''),
    hits = $state.raw<SearchHit[]>([]),
    searched = $state(''),
    busy = $state(false),
    note = $state('');
  let turn = 0;
  $effect(() => {
    const q = text.trim(),
      business_id = app.business?.id,
      mine = ++turn;
    if (!business_id || q.length < 2) {
      hits = [];
      searched = '';
      return;
    }
    const t = setTimeout(() => {
      call('search', { business_id, query: q, limit: 8 })
        .then((r) => {
          if (mine !== turn) return;
          hits = r.groups.flatMap((g) => g.hits).filter((h) => evidence.includes(h.ref.kind));
          searched = q;
        })
        .catch(problem);
    }, 180);
    return () => clearTimeout(t);
  });

  async function attach(title: string, how: { ref?: RecordRef; source?: ImportSource }) {
    const business_id = app.business?.id;
    if (!business_id || busy) return;
    busy = true;
    try {
      const after = await call('chargeback_evidence_attach', {
        business_id,
        chargeback_id: caseId,
        kind,
        title,
        note: note.trim() || null,
        ...how,
      });
      changed();
      const added = after.checklist
        .find((s) => s.kind === kind)
        ?.items.filter((i) => i.id != null)
        .sort((a, b) => b.id! - a.id!)[0];
      say(`Attached to ${label.toLowerCase()}.`, {
        undo: added?.id
          ? async () => {
              await call('chargeback_evidence_detach', { business_id, evidence_id: added.id! }).catch(problem);
              changed();
            }
          : undefined,
      });
      close();
    } catch (e) {
      problem(e);
    } finally {
      busy = false;
    }
  }
  function chosen(file: File) {
    if (file.size > 20 * 1024 * 1024) return problem(new Error('That file is over 20 MB. Attach a smaller copy.'));
    const reader = new FileReader();
    reader.onload = () => {
      const data_base64 = String(reader.result).split(',')[1] ?? '';
      void attach(file.name, { source: { kind: 'bytes', name: file.name, data_base64 } });
    };
    reader.onerror = () => problem(new Error('The file could not be read.'));
    reader.readAsDataURL(file);
  }
</script>

<SheetFrame size="small" title="Attach {label.toLowerCase()}" sub={howToGet[kind]}>
  <section class="well">
    <h2>From a file</h2>
    <FilePick
      accept=".pdf,image/*"
      {busy}
      action="Attach file"
      onfile={chosen}
      onpath={(path) => attach(path.split(/[\\/]/).pop()!, { source: { kind: 'path', path } })}
    />
    <label class="field gap">Note, optional<input autocomplete="off" bind:value={note} maxlength="200" /></label>
  </section>
  <section class="well">
    <h2>From your records</h2>
    <label class="field">
      Search<input autocomplete="off" type="search" bind:value={text} placeholder="Name, amount or file" />
    </label>
    {#each hits as h (h.ref.kind + h.ref.id)}
      <div class="line">
        <span>
          {h.title}<small>{h.subtitle}{h.date ? `, ${day(h.date, app.business?.as_of_date ?? undefined)}` : ''}</small>
        </span>
        <span class="end">
          {#if h.amount}<b class="num">{money(h.amount)}</b>{/if}
          <Button size="s" {busy} onclick={() => attach(h.title, { ref: h.ref })}>Attach</Button>
        </span>
      </div>
    {:else}
      {#if searched}<p class="note">Nothing matches “{searched}”.</p>{/if}
    {/each}
    {#if !searched && linked.length}
      <p class="note gap">Records already linked to this dispute</p>
      {#each linked as r (r.ref.kind + r.ref.id + r.description)}
        <div class="line">
          <span>{r.description}<small>{r.date ? day(r.date, app.business?.as_of_date ?? undefined) : ''}</small></span>
          <span class="end">
            <b class="num">{money(r.amount)}</b>
            <Button size="s" {busy} onclick={() => attach(r.description, { ref: r.ref })}>Attach</Button>
          </span>
        </div>
      {/each}
    {/if}
  </section>
</SheetFrame>

<style>
  .gap {
    margin-top: 18px;
  }
  .end {
    display: flex;
    align-items: center;
    gap: 12px;
    flex: none;
  }
</style>
