<script lang="ts">
  // A reminder the owner edits, copies or saves. The app never sends it.
  import { call, revealFile, isTauri } from '../../lib/api/client';
  import type { ReminderDraft, ReminderStage } from '../../lib/api/types';
  import Sources from '../../lib/evidence/Sources.svelte';
  import { openRef } from '../../lib/evidence/open';
  import { day, money, plural } from '../../lib/format';
  import { app, changed } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Why from '../../lib/ui/Why.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  let { invoiceId, draftId = null }: { invoiceId: number; draftId?: number | null; close?: () => void } = $props();
  const business_id = app.business!.id;
  const inv = query('invoice_get', () => ({ business_id, id: invoiceId }));
  const s = $derived(inv.data?.summary);

  let tone = $state(''),
    draft = $state<ReminderDraft | null>(null),
    pristine = '';
  // A saved draft opens as it was; otherwise a fresh one follows the tone.
  $effect(() => {
    if (draft || !inv.data) return;
    const saved = inv.data.reminders.find((r) => r.id === draftId);
    if (saved) {
      tone = saved.stage;
      use(saved);
    } else void fresh(inv.data.reminders.length ? 'second' : 'first');
  });
  const empty = $derived(!!draft && (!draft.subject.trim() || !draft.body.trim()));
  const badEmail = $derived(!!draft?.to_email && !/^\S+@\S+\.\S+$/.test(draft.to_email.trim()));
  function use(r: ReminderDraft) {
    draft = { ...r };
    pristine = r.subject + r.body;
  }
  async function fresh(stage: string) {
    tone = stage;
    try {
      use(await call('reminder_draft', { business_id, invoice_id: invoiceId, stage: stage as ReminderStage }));
    } catch (e) {
      problem(e);
    }
  }
  function change(stage: string) {
    const edited = draft && draft.subject + draft.body !== pristine ? $state.snapshot(draft) : null;
    void fresh(stage).then(() => {
      if (edited)
        say('Your edits were replaced by the new tone.', {
          undo: () => void ((draft = edited as ReminderDraft), (tone = edited.stage)),
        });
    });
  }
  async function copy() {
    try {
      await navigator.clipboard.writeText(`${draft!.subject}\n\n${draft!.body}`);
      say('Copied. Paste it into your own email.');
    } catch {
      say('Copying was blocked. Select the text and copy it.', { tone: 'problem' });
    }
  }
  async function save() {
    const r = await call('reminder_save', { business_id, draft: $state.snapshot(draft!) as ReminderDraft });
    use(r);
    changed();
    return r;
  }
  async function keep() {
    try {
      await save();
      say('Draft saved with the invoice.');
    } catch (e) {
      problem(e);
    }
  }
  async function file() {
    try {
      const r = await save();
      const out = await call('reminder_export', { business_id, draft_id: r.id! });
      say(`Saved as ${out.file_name}.`);
      if (isTauri) await revealFile(out.path);
    } catch (e) {
      problem(e);
    }
  }
</script>

<SheetFrame
  size="medium"
  ready={!!draft || !!inv.error}
  title={s ? `Reminder for ${s.customer_name}` : 'Reminder'}
  sub="Edit it, then copy it or save it. DepositTrail never sends anything to a customer."
>
  {#snippet lead()}
    <div class="tones">
      <Segmented
        size="s"
        label="Tone"
        options={[
          { id: 'first', label: 'First, friendly' },
          { id: 'second', label: 'Second, direct' },
          { id: 'later', label: 'Later, firm' },
        ]}
        bind:value={() => tone, (v) => change(v)}
      />
    </div>
  {/snippet}
  {#if draft}
    <section class="well">
      <label class="lbl">
        Subject<input
          autocomplete="off"
          class="field"
          maxlength="200"
          aria-invalid={!draft.subject.trim()}
          bind:value={draft.subject}
        />
      </label>
      <label class="lbl body">
        Message<textarea
          spellcheck="true"
          class="field"
          rows="12"
          aria-invalid={!draft.body.trim()}
          bind:value={draft.body}></textarea>
      </label>
      <label class="lbl">
        Their email, optional<input
          autocomplete="off"
          class="field"
          type="email"
          aria-invalid={badEmail}
          value={draft.to_email ?? ''}
          oninput={(e) => (draft!.to_email = e.currentTarget.value || null)}
        />
      </label>
      <Why
        text={empty
          ? 'A reminder needs a subject and a message.'
          : badEmail && 'That does not look like an email address. Leave it empty if you do not have one.'}
      />
    </section>
  {:else if inv.error}<p role="alert">{inv.error.message}</p>{/if}
  {#snippet side()}
    {#if s && inv.data}
      <Panel class="pad" r={32} fill="var(--well)" edge="none">
        <h2>Filled from your records</h2>
        <dl>
          <dt>Invoice</dt>
          <dd><button class="link" onclick={(e) => openRef(e.currentTarget, s.ref, s.number)}>{s.number}</button></dd>
          <dt>Customer</dt>
          <dd>
            <button class="link" onclick={(e) => openRef(e.currentTarget, s.customer, s.customer_name)}>
              {s.customer_name}
            </button>
          </dd>
          <dt>Issued</dt>
          <dd>{day(s.issued_on)}</dd>
          {#if s.due_on}<dt>Due</dt>
            <dd>{day(s.due_on)}{s.days_overdue ? `, ${plural(s.days_overdue, 'day')} ago` : ''}</dd>{/if}
          <dt>Outstanding</dt>
          <dd class="num">{money(s.open)}</dd>
        </dl>
        {#if inv.data.sources.length}<p class="dim">From <Sources sources={inv.data.sources} max={2} /></p>{/if}
      </Panel>
    {/if}
  {/snippet}
  {#snippet footer()}
    <Button disabled={!draft || empty || badEmail} onclick={file}>Save as a file</Button>
    <Button disabled={!draft || empty || badEmail} onclick={keep}>Save draft</Button>
    <Button tone="dark" disabled={!draft || empty} onclick={copy}>Copy text</Button>
  {/snippet}
</SheetFrame>

<style>
  .tones {
    margin-top: 14px;
  }
  .lbl {
    margin-bottom: 10px;
  }
  .body textarea {
    min-height: 200px;
  }
  dl {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 8px 14px;
    margin: 6px 0 12px;
    font-size: var(--t-label);
  }
  dt {
    color: var(--ink-3);
  }
  dd {
    margin: 0;
    text-align: right;
    overflow-wrap: break-word;
  }
</style>
