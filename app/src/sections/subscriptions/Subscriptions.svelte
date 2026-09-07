<script lang="ts">
  import { fade } from 'svelte/transition';
  import type { RecurringSummary, RenewalEntry } from '../../lib/api/types';
  import { openDrill, openRef, surface } from '../../lib/evidence/open';
  import { day, money, percent, plural } from '../../lib/format';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { nav } from '../../lib/stage/navigate.svelte';
  import { stage } from '../../lib/stage/geometry.svelte';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Missing from '../../lib/ui/Missing.svelte';
  import Orb from '../../lib/ui/Orb.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import Marks from './Marks.svelte';
  import RenewalSheet from './RenewalSheet.svelte';
  import Steps from './Steps.svelte';
  import Timeline from './Timeline.svelte';
  import { cadence, marks } from './words';
  import { edges } from '../../lib/design/edges';

  const asOf = $derived(app.business?.as_of_date ?? new Date().toISOString().slice(0, 10));
  const plus = (iso: string, n: number) => {
    const d = new Date(iso + 'T00:00:00Z');
    d.setUTCDate(d.getUTCDate() + n);
    return d.toISOString().slice(0, 10);
  };
  const list = query('recurring_list', () => (app.business ? { business_id: app.business.id } : null));
  const soon = query('renewals_calendar', () =>
    app.business ? { business_id: app.business.id, start: asOf, end: plus(asOf, 60) } : null,
  );
  const year = query('renewals_calendar', () =>
    app.business ? { business_id: app.business.id, start: asOf, end: plus(asOf, 365) } : null,
  );
  const rows = $derived(list.data?.rows ?? []);
  const series = $derived(new Map(rows.map((r) => [r.ref.id, r])));
  const entries = $derived(soon.data ?? []);
  const contracts = $derived((year.data ?? []).filter((e) => e.basis === 'contract'));

  const up = $derived(
    rows
      .filter((r) => r.flags.includes('price_increase') && r.classification !== 'canceled')
      .sort((a, b) => (b.change_ppm ?? 0) - (a.change_ppm ?? 0)),
  );
  const trials = $derived(rows.filter((r) => r.flags.includes('trial_to_paid')));
  const still = $derived(rows.filter((r) => r.flags.includes('charged_after_cancel')));

  // The selection follows the charge itself, so a new date on the track does not move it.
  const key = (e: RenewalEntry) => `${e.series.id}:${e.date}:${e.basis}`;
  let picked = $state('');
  const sel = {
    get at() {
      return Math.max(
        0,
        entries.findIndex((e) => key(e) === picked),
      );
    },
    set at(i: number) {
      const e = entries[i];
      if (e) picked = key(e);
    },
  };
  const at = $derived(entries[sel.at]);

  let filter = $state('all');
  const filtered = $derived(
    rows.filter((r) =>
      filter === 'all'
        ? true
        : filter === 'up'
          ? r.flags.includes('price_increase')
          : filter === 'new'
            ? r.classification === 'unreviewed'
            : r.classification === filter,
    ),
  );
  const count = (f: (r: RecurringSummary) => boolean) => rows.filter(f).length;
  const filters = $derived([
    { id: 'all', label: 'All' },
    { id: 'new', label: `Not reviewed ${count((r) => r.classification === 'unreviewed')}` },
    { id: 'up', label: `Went up ${count((r) => r.flags.includes('price_increase'))}` },
    { id: 'investigate', label: 'Investigate' },
    { id: 'canceled', label: 'Canceled' },
  ]);

  // Only the rows in view are built, so a long list scrolls like a short one.
  const ROW = 60;
  let box: HTMLElement | undefined = $state(),
    top = $state(0),
    view = $state(300);
  const from = $derived(Math.max(0, Math.floor(top / ROW) - 4)),
    to = $derived(Math.min(filtered.length, Math.ceil((top + view) / ROW) + 4));
  $effect(() => {
    void filter;
    box?.scrollTo({ top: 0 });
  });

  const openSeries = (el: HTMLElement | null, ref: { id: number }, name: string) =>
    openRef(el, { kind: 'recurring_series', id: ref.id }, name);
  const addDate = (e: Event) => openLayer(surface(e, '.panel'), RenewalSheet as never, {}, 'Add a renewal date');
  $effect(() => {
    const want = nav.intent as { series?: number; ref?: { id: number } } | null;
    const id = want?.series ?? want?.ref?.id;
    const found = entries.find((e) => e.series.id === id);
    if (found) picked = key(found);
  });
  const next = $derived(entries[0]);
  const WORDS = ['No', 'One', 'Two', 'Three', 'Four', 'Five', 'Six', 'Seven', 'Eight', 'Nine'];
  const title = $derived(
    up.length
      ? `${WORDS[up.length] ?? up.length} ${up.length === 1 ? 'charge has' : 'charges have'} gone up`
      : next
        ? 'No price has gone up'
        : 'Nothing is due to renew',
  );
  const month = $derived(entries.filter((e) => e.date <= plus(asOf, 30)));
  // One row at a time shows the four choices, in place.
  let reviewing = $state<number | null>(null);
  const focusFirst = (node: HTMLElement) => node.querySelector<HTMLElement>('button')?.focus({ preventScroll: true });
  function done(row: HTMLElement) {
    reviewing = null;
    requestAnimationFrame(() => row.querySelector<HTMLElement>('.rev')?.focus({ preventScroll: true }));
  }
  const about = (e: RenewalEntry) => (e.certainty === 'estimate' ? 'about ' : '') + money(e.amount);
</script>

{#if list.data && entries.length}
  <div
    class="focal"
    style:overflow="clip"
    style:height="{stage.shelfY}px"
    in:fade={{ duration: 260 }}
    out:fade={{ duration: 110 }}
  >
    {#if stage.w}<Timeline
        {entries}
        {series}
        {asOf}
        bind:sel={sel.at}
        width={stage.w}
        height={stage.shelfY}
        onopen={(e: RenewalEntry, el: HTMLElement) => openSeries(el, e.series, e.name)}
      />{/if}
  </div>
{/if}

<div class="content" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
  {#if list.data && rows.length}
    <div class="say">
      <h1>{title}</h1>
      <p>
        {#if next}Next: {next.name}, {about(next)} on {day(next.date, asOf)}.{:else}No charge is expected in the next 60
          days.{/if}
      </p>
    </div>

    <Panel class="ctl" r={26} fill="var(--glass)" edge="var(--glass-edge)">
      {#if at}
        <div class="ctl-h">
          <b>{at.name}</b><span class="num">{sel.at + 1} of {entries.length}</span>
        </div>
        <p class="num">
          {money(at.amount)} on {day(at.date, asOf)}<br />{at.basis === 'contract'
            ? 'Date from your contract'
            : 'Estimate from past charges'}
        </p>
        <div class="ctl-b">
          <Button size="s" tone="dark" onclick={(e) => openSeries(surface(e, '.panel'), at.series, at.name)}>
            Open
          </Button>
          <Button size="s" disabled={entries.length < 2} onclick={() => (sel.at = (sel.at + 1) % entries.length)}>
            Next
          </Button>
        </div>
      {:else}<p>Nothing expected in the next 60 days.</p>{/if}
    </Panel>

    <div class="band" style:top="{stage.shelfY + 13}px">
      <Segmented size="s" label="Show" options={filters} bind:value={filter} />
    </div>

    <div class="bay" style:left="{stage.nestW + 12}px" style:top="{stage.shelfY + 56}px">
      <Panel class="list" r={32}>
        <div
          class="scroll"
          {@attach edges}
          bind:this={box}
          bind:clientHeight={view}
          onscroll={() => (top = box?.scrollTop ?? 0)}
          role="list"
          aria-label="Repeating charges"
        >
          <div class="pad" style:height="{filtered.length * ROW}px">
            {#each filtered.slice(from, to) as r, i (r.ref.id)}
              <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
              <div
                role="listitem"
                class="r"
                style:transform="translateY({(from + i) * ROW}px)"
                onkeydown={(e) => e.key === 'Escape' && reviewing === r.ref.id && done(e.currentTarget)}
              >
                {#if reviewing === r.ref.id}
                  <div class="choices" {@attach focusFirst}>
                    <b>{r.name}</b>
                    <Marks series={r} onpick={() => (reviewing = null)} />
                  </div>
                  <button class="rev key" onclick={(e) => done(e.currentTarget.parentElement!)}>Close</button>
                {:else}
                  <button class="who" onclick={(e) => openSeries(e.currentTarget.parentElement, r.ref, r.name)}>
                    <b>{r.name}</b>
                    <small>
                      {cadence[r.cadence]}{r.next_expected_on ? `, next ${day(r.next_expected_on, asOf)}` : ''}
                    </small>
                  </button>
                  <Steps
                    values={r.history_minor}
                    label="Last {plural(Math.min(12, r.history_minor.length), 'charge')} of {r.name}"
                  />
                  <button class="amt num" onclick={(e) => openDrill(e.currentTarget.parentElement!, r.drill, r.name)}>
                    <b>{money(r.last)}</b>
                    <small>
                      {r.flags.includes('charged_after_cancel')
                        ? 'Charged after cancel'
                        : r.flags.includes('price_increase') && r.change_ppm
                          ? `Up ${percent(r.change_ppm, 0)}`
                          : r.flags.includes('trial_to_paid')
                            ? 'Was a trial'
                            : ''}
                    </small>
                  </button>
                  <button
                    class="rev key"
                    aria-label="Review {r.name}{r.classification === 'unreviewed'
                      ? ''
                      : `, marked ${marks.find((m) => m.id === r.classification)?.label.toLowerCase()}`}"
                    onclick={() => (reviewing = r.ref.id)}
                  >
                    {marks.find((m) => m.id === r.classification)?.label ?? 'Review'}
                  </button>
                {/if}
              </div>
            {/each}
          </div>
          {#if !filtered.length}
            <div class="none">
              <p>
                {filter === 'up'
                  ? 'No price rise has been found.'
                  : filter === 'new'
                    ? 'Every charge has been reviewed.'
                    : filter === 'investigate'
                      ? 'No charge is marked to investigate.'
                      : filter === 'canceled'
                        ? 'No charge is marked canceled.'
                        : 'No repeating charges found.'}
              </p>
              {#if filter !== 'all'}
                <Button size="s" onclick={() => (filter = 'all')}>Show all</Button>
              {/if}
            </div>
          {/if}
        </div>
      </Panel>
    </div>

    <div class="nest" style:width="{stage.nestW - 14}px" style:height="{stage.nestH - 14}px">
      <Panel class="month" shape="knob-tr" r={34} ring={9} fill="var(--well)" edge="none">
        <h2>Every<br />month</h2>
        <button
          class="total num"
          onclick={(e) => openDrill(surface(e, '.panel'), list.data!.monthly_drill, 'Subscriptions')}
        >
          {money(list.data.monthly_total, { whole: true })}
        </button>
        <p>
          {plural(
            count((r) => r.kind === 'subscription'),
            'subscription',
          )}.
          {#if list.data.obligations_total.minor}Payroll, rent, taxes, loans and suppliers add
            <button
              class="more num"
              onclick={(e) =>
                openDrill(surface(e, '.panel'), list.data!.obligations_drill, 'Payroll, rent and other obligations')}
            >
              {money(list.data.obligations_total, { whole: true })}
            </button>{/if}
        </p>
      </Panel>
      <div class="kn">
        <Orb
          size={50}
          tone="dark"
          label="Open the subscriptions behind this total"
          onclick={(e: MouseEvent) => openDrill(surface(e, '.nest'), list.data!.monthly_drill, 'Subscriptions')}
        />
      </div>
    </div>
  {:else if list.data}
    <h1 class="statement">No repeating charges found yet</h1>
    <div class="gone">
      <Missing
        reason="A charge is listed once it appears a few times in your bank or card records."
        needs={['bank or card statements']}
      />
    </div>
  {:else if list.error}
    <h1 class="statement">Subscriptions could not be read</h1>
    <p class="gone">{list.error.message}</p>
  {/if}
</div>

<div class="aside" {@attach edges} in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
  {#if list.data && rows.length && soon.settled && year.settled}
    <Panel class="ups" r={36} ring={7} fill="var(--well)" edge="none">
      <h2>Went up</h2>
      <div class="rows" {@attach edges}>
        {#each [...still, ...up.filter((u) => !still.includes(u))] as r (r.ref.id)}
          <button class="u hov" onclick={(e) => openSeries(e.currentTarget, r.ref, r.name)}>
            <b>{r.name}</b>
            <b class="num">{money(r.last)}</b>
            <small class="num">
              {r.flags.includes('charged_after_cancel')
                ? 'Charged after you marked it canceled'
                : r.previous
                  ? `was ${money(r.previous)}`
                  : 'Price changed'}
            </small>
            <small class="num">{r.change_ppm ? `Up ${percent(r.change_ppm, 0)}` : ''}</small>
          </button>
        {:else}<p class="quiet">No price has gone up in the records.</p>{/each}
      </div>
    </Panel>

    {#if month.length}<Panel class="month30" r={36} ring={7} fill="var(--well)" edge="none">
        <h2>Next 30 days</h2>
        <div class="dates" {@attach edges}>
          {#each month as e (e.series.id + e.date + e.basis)}
            <button class="d hov" onclick={(ev) => openSeries(ev.currentTarget, e.series, e.name)}>
              <small class="num">{day(e.date, asOf)}</small><span>{e.name}</span><b class="num">{money(e.amount)}</b>
            </button>
          {/each}
        </div>
      </Panel>{/if}

    <Panel class="trials" r={36} ring={7} fill="var(--well-2)" edge="none">
      <h2>Trials that became paid</h2>
      {#each trials.slice(0, 3) as r (r.ref.id)}
        <button class="t hov" onclick={(e) => openSeries(e.currentTarget, r.ref, r.name)}>
          <span>{r.name}</span><b class="num">{money(r.last)}</b>
        </button>
      {:else}<p class="quiet">None found.</p>{/each}
    </Panel>

    <Panel class="renew" r={36} ring={7} fill="var(--well-2)" edge="none">
      <div class="rh">
        <h2>Contract renewals</h2>
        <Button size="s" onclick={addDate}>Add date</Button>
      </div>
      {#each contracts.slice(0, 3) as e (e.series.id + e.date)}
        <button class="t hov" onclick={(ev) => openSeries(ev.currentTarget, e.series, e.name)}>
          <span>{e.name}<small>Renews {day(e.date, asOf)}</small></span><b class="num">{money(e.amount)}</b>
        </button>
      {:else}<p class="quiet">Add the date from a contract and it appears here and on the timeline.</p>{/each}
    </Panel>
  {/if}
</div>

<style>
  .say {
    position: absolute;
    left: var(--st-x);
    top: var(--st-say);
    width: min(100% - 330px, 440px);
  }
  h1 {
    font-size: var(--t-display);
    font-weight: 600;
    letter-spacing: -0.036em;
    word-spacing: 0.05em;
    line-height: 1.01;
    text-wrap: balance;
  }
  .say p {
    margin-top: 12px;
    color: var(--ink-2);
    font-size: var(--t-lead);
    line-height: 1.35;
  }
  .content :global(.ctl) {
    position: absolute;
    right: var(--st-edge);
    top: var(--st-say);
    width: 250px;
    padding: 17px 18px 16px;
  }
  .ctl-h {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 8px;
  }
  .ctl-h b {
    font-size: var(--t-lead);
    font-weight: 600;
    letter-spacing: -0.02em;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .ctl-h span,
  .content :global(.ctl p) {
    color: var(--ink-3);
    font-size: var(--t-label);
    white-space: nowrap;
  }
  .ctl-b {
    display: flex;
    gap: 6px;
    margin-top: 12px;
  }
  .ctl-b :global(.dark) {
    flex: 1;
    padding: 0;
  }
  .band {
    position: absolute;
    left: var(--st-edge);
    right: var(--st-edge);
    display: flex;
  }
  .bay :global(.list) {
    height: 100%;
    padding: 8px 8px;
    container-type: inline-size;
  }
  .scroll {
    height: 100%;
    overflow: auto;
  }
  .pad {
    position: relative;
  }
  .r {
    position: absolute;
    left: 0;
    right: 0;
    height: 60px;
    padding: 0 10px;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 59px 108px 92px;
    gap: 12px;
    align-items: center;
    box-shadow: inset 0 -1px 0 var(--line);
  }
  .choices {
    grid-column: 1 / 4;
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .choices b {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
  }
  .rev {
    grid-column: 4;
    display: grid;
    place-items: center;
    height: 30px;
    border-radius: 99px;
    background: var(--pearl);
    color: var(--on-pearl);
    font-size: var(--t-micro);
    font-weight: 560;
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .who,
  .amt {
    display: grid;
    min-width: 0;
    line-height: 1.25;
  }
  .who b {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .r small {
    color: var(--ink-3);
    font-size: var(--t-micro);
    min-height: 15px;
    white-space: nowrap;
  }
  .amt {
    text-align: right;
  }
  .amt b {
    font-weight: 600;
  }
  .none {
    padding: 20px;
    color: var(--ink-2);
    display: grid;
    justify-items: start;
    gap: 12px;
  }
  .nest :global(.month) {
    height: 100%;
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
  }
  h2 {
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.025em;
    line-height: 1.22;
  }
  .total {
    margin-top: auto;
    align-self: flex-start;
    font-size: var(--t-big);
    font-weight: 600;
    letter-spacing: -0.04em;
    line-height: 1.15;
  }
  .nest :global(.month p) {
    color: var(--ink-3);
    font-size: var(--t-micro);
    line-height: 1.35;
  }
  .aside {
    grid-auto-rows: max-content;
    align-content: start;
    gap: 14px;
    overflow-y: auto;
    scrollbar-width: none;
  }
  .aside :global(.month30) {
    padding: 16px 20px;
  }
  .dates {
    margin-top: 6px;
    max-height: max(130px, 24cqh);
    overflow-y: auto;
    scrollbar-width: none;
  }
  .d {
    display: grid;
    grid-template-columns: 82px minmax(0, 1fr) auto;
    gap: 10px;
    align-items: baseline;
    width: 100%;
    padding: 4px 0;
    font-size: var(--t-label);
  }
  .d small {
    color: var(--ink-3);
  }
  .d span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .d b {
    font-weight: 600;
  }
  .aside :global(.ups) {
    padding: 16px 14px 12px;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .aside :global(.ups > h2) {
    padding: 0 8px 10px;
  }
  .aside :global(.trials),
  .aside :global(.renew) {
    padding: 16px 20px;
  }
  .rows {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: grid;
    align-content: start;
    gap: 6px;
  }
  .u {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 1px 12px;
    padding: 10px 18px;
    border-radius: 24px;
    background: var(--pearl);
    color: var(--on-pearl);
  }
  .u b {
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .u b:nth-child(2),
  .u small:last-child {
    text-align: right;
  }
  .u small {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .t {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    padding: 6px 0;
  }
  .t span {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .t small {
    display: block;
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .quiet {
    color: var(--ink-3);
    font-size: var(--t-label);
    margin-top: 4px;
  }
  .rh {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    margin-bottom: 4px;
  }
  .gone {
    position: absolute;
    left: var(--st-x);
    top: 210px;
    max-width: 44ch;
  }
  @container (max-width: 520px) {
    .r {
      grid-template-columns: minmax(0, 1fr) 108px 92px;
    }
    .choices {
      grid-column: 1 / 3;
    }
    .choices b {
      display: none;
    }
    .rev {
      grid-column: -2;
    }
    .r :global(svg) {
      display: none;
    }
  }
  @container room (max-width:1090px) {
    .aside {
      align-items: start;
      overflow: visible;
      grid-template: 'a b' auto 'a c' auto 'd d' auto / 1fr 1fr;
      padding: 0 10px 14px;
    }
    .aside :global(.ups) {
      grid-area: a;
      max-height: 420px;
    }
    .aside :global(.trials) {
      grid-area: b;
    }
    .aside :global(.renew) {
      grid-area: c;
    }
    .aside :global(.month30) {
      grid-area: d;
    }
  }
</style>
