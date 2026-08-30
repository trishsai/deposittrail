<script lang="ts">
  // Quotes the owner typed in, estimated on their own card sales. No market rates are assumed.
  import { call } from '../../lib/api/client';
  import type { Offer, PeriodKind } from '../../lib/api/types';
  import { money, plural } from '../../lib/format';
  import { app, changed } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  import { decimal, periods, plain } from './words';

  let { processorId, period }: { processorId: number | null; period: PeriodKind } = $props();
  // svelte-ignore state_referenced_locally
  let span = $state<string>(period);
  const business = $derived(app.business?.id);
  const offers = query('fees_offers_list', () => (business ? { business_id: business } : null));
  const q = query('fees_offers_compare', () =>
    business && offers.data?.length
      ? {
          business_id: business,
          processor_id: processorId,
          period: { kind: span as PeriodKind },
          offer_ids: offers.data.flatMap((o) => (o.id == null ? [] : [o.id])),
        }
      : null,
  );
  const r = $derived(offers.data?.length && q.data?.state === 'ok' ? q.data.data : null);

  const blank = { name: '', provider: '', percent: '', per: '', monthly: '', dispute: '', notes: '' };
  let form = $state({ ...blank }),
    editing = $state<number | null>(null),
    error = $state(''),
    busy = $state(false);
  function edit(o: Offer) {
    editing = o.id ?? null;
    form = {
      name: o.name,
      provider: o.provider ?? '',
      percent: plain(o.percent_rate_ppm, 4),
      per: plain(o.per_transaction.minor, 2),
      monthly: plain(o.monthly_fee.minor, 2),
      dispute: o.dispute_fee ? plain(o.dispute_fee.minor, 2) : '',
      notes: o.notes ?? '',
    };
    error = '';
    document.getElementById('offer-name')?.focus();
  }
  const reset = () => {
    editing = null;
    form = { ...blank };
    error = '';
  };
  const wrong = (text: string, places: number) => !!text.trim() && decimal(text, places) == null;
  const tooMuch = $derived((decimal(form.percent, 4) ?? 0) > 1_000_000);
  async function save(e: Event) {
    e.preventDefault();
    if (!business) return;
    const currency = app.business?.currency ?? 'USD';
    const rate = decimal(form.percent, 4),
      per = decimal(form.per || '0', 2),
      monthly = decimal(form.monthly || '0', 2),
      dispute = form.dispute.trim() ? decimal(form.dispute, 2) : null;
    if (!form.name.trim()) return (error = 'Give the quote a name.');
    if (!form.percent.trim()) return (error = 'Enter the percent of each sale, or 0 if there is none.');
    if (tooMuch) return (error = 'A percent of each sale cannot be more than 100.');
    if (rate == null || per == null || monthly == null || (form.dispute.trim() && dispute == null))
      return (error = 'Use plain numbers, such as 2.60 for percent and 0.10 for dollars.');
    busy = true;
    try {
      await call('fees_offer_save', {
        business_id: business,
        offer: {
          id: editing,
          name: form.name.trim(),
          provider: form.provider.trim() || null,
          percent_rate_ppm: rate,
          per_transaction: { minor: per, currency },
          monthly_fee: { minor: monthly, currency },
          dispute_fee: dispute == null ? null : { minor: dispute, currency },
          notes: form.notes.trim() || null,
        },
      });
      say(editing ? 'Quote updated.' : 'Quote added.');
      reset();
      changed();
    } catch (err) {
      error = err instanceof Error ? err.message : String(err);
    } finally {
      busy = false;
    }
  }
  async function remove(o: Offer) {
    if (!business || o.id == null) return;
    try {
      await call('fees_offer_delete', { business_id: business, id: o.id });
      if (editing === o.id) reset();
      changed();
      say(`Removed ${o.name}.`, {
        undo: async () => {
          await call('fees_offer_save', { business_id: business, offer: { ...o, id: null } }).catch(problem);
          changed();
        },
      });
    } catch (e) {
      problem(e);
    }
  }
</script>

<SheetFrame
  size={(offers.data?.length ?? 0) >= 2 ? 'large' : 'small'}
  ready={!!offers.data && (!offers.data.length || !!q.data)}
  title="Compare offers"
  sub="Each quote is applied to the card sales you actually had. The result is an estimate."
>
  {#snippet lead()}
    <div class="who"><Segmented size="s" label="Sales used" options={periods} bind:value={span} /></div>
    {#if r}
      <p class="mix num">
        {r.period.label}: {money(r.mix.card_volume)} of card sales, {plural(r.mix.transaction_count, 'sale')},
        {plural(r.mix.dispute_count, 'dispute')}. You paid {money(r.current)}.
      </p>
    {/if}
  {/snippet}
  {#if q.data?.state === 'not_available' && offers.data?.length}<p>{q.data.reason}</p>{/if}
  {#if r}
    <div class="quotes">
      {#each r.offers as o (o.offer.id)}
        <article>
          <h2>{o.offer.name}</h2>
          {#if o.offer.provider}<p class="note">{o.offer.provider}</p>{/if}
          <b class="est num">{money(o.estimated)}</b>
          <p class="note">
            estimated, {o.difference.minor === 0
              ? 'the same as now'
              : `${money({ ...o.difference, minor: Math.abs(o.difference.minor) })} ${o.difference.minor < 0 ? 'less' : 'more'} than now`}
          </p>
          {#each o.lines as l (l.label)}
            <div class="line">
              <span>{l.label}<small>{l.calculation}</small></span><b class="num">{money(l.amount)}</b>
            </div>
          {/each}
          {#if o.offer.notes}<p class="note">{o.offer.notes}</p>{/if}
          <div class="btns">
            <Button size="s" onclick={() => edit(o.offer)}>Edit</Button>
            <Button size="s" onclick={() => remove(o.offer)}>Remove</Button>
          </div>
        </article>
      {/each}
    </div>
    <section class="well">
      <h2>Assumptions</h2>
      {#each r.assumptions as a (a)}<p class="note">{a}</p>{/each}
    </section>
  {/if}

  <section class="well add">
    <h2>{editing ? 'Edit this quote' : 'Add a quote'}</h2>
    <form id="offer" onsubmit={save}>
      <label class="field">
        Name<input
          autocomplete="off"
          id="offer-name"
          bind:value={form.name}
          maxlength="60"
          aria-invalid={!!error && !form.name.trim()}
        />
      </label>
      <label class="field">
        Company, optional<input autocomplete="off" bind:value={form.provider} maxlength="60" />
      </label>
      <label class="field">
        Percent of each sale<input
          autocomplete="off"
          bind:value={form.percent}
          inputmode="decimal"
          placeholder="2.60"
          aria-invalid={wrong(form.percent, 4) || tooMuch || (!!error && !form.percent.trim())}
        />
      </label>
      <label class="field">
        Fee per sale<input
          autocomplete="off"
          bind:value={form.per}
          inputmode="decimal"
          placeholder="0.10"
          aria-invalid={wrong(form.per, 2)}
        />
      </label>
      <label class="field">
        Monthly fee<input
          autocomplete="off"
          bind:value={form.monthly}
          inputmode="decimal"
          placeholder="0.00"
          aria-invalid={wrong(form.monthly, 2)}
        />
      </label>
      <label class="field">
        Dispute fee, optional<input
          autocomplete="off"
          bind:value={form.dispute}
          inputmode="decimal"
          aria-invalid={wrong(form.dispute, 2)}
        />
      </label>
      <label class="field wide">
        Notes, optional<input autocomplete="off" bind:value={form.notes} maxlength="200" />
      </label>
    </form>
    {#if error}<p class="problem" role="alert">{error}</p>{/if}
  </section>
  {#snippet footer()}
    {#if editing}<Button onclick={reset}>Stop editing</Button>{/if}
    <Button tone="dark" type="submit" form="offer" {busy}>{editing ? 'Save quote' : 'Add quote'}</Button>
  {/snippet}
</SheetFrame>

<style>
  .who {
    margin-top: 14px;
  }
  .mix {
    margin-top: 10px;
    color: var(--ink-2);
    font-size: var(--t-label);
  }
  .quotes {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
    gap: 14px;
    margin-bottom: 10px;
  }
  .add {
    margin-top: 10px;
  }
  article {
    background: var(--well);
    border-radius: 30px;
    padding: 16px 18px;
    min-width: 0;
    overflow-wrap: break-word;
  }
  .est {
    display: block;
    font-size: var(--t-big);
    font-weight: 600;
    letter-spacing: -0.04em;
    margin-top: 6px;
  }
  .btns {
    display: flex;
    gap: 6px;
    margin-top: 12px;
  }
  form {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    gap: 12px;
  }
  .wide {
    grid-column: 1 / -1;
  }
</style>
