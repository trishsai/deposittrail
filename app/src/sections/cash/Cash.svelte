<script lang="ts">
  import { fade } from 'svelte/transition';
  import type { WeekSummary } from '../../lib/api/types';
  import { addDays, day, mondayOf, money, plural, span } from '../../lib/format';
  import { stage } from '../../lib/stage/geometry.svelte';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { nav } from '../../lib/stage/navigate.svelte';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Missing from '../../lib/ui/Missing.svelte';
  import Orb from '../../lib/ui/Orb.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import Weeks from '../../lib/ui/Weeks.svelte';
  import AssumptionsSheet from './AssumptionsSheet.svelte';
  import BalancePath from './BalancePath.svelte';
  import BridgeSheet from './BridgeSheet.svelte';
  import CanPay from './CanPay.svelte';
  import ScenarioPanel from './ScenarioPanel.svelte';
  import WeekSheet from './WeekSheet.svelte';
  import { HORIZON, reset, run, what } from './scenario.svelte';

  const business_id = app.business!.id;
  if (what.business !== business_id) {
    reset();
    what.business = business_id;
  }
  // Records changed: the what-if is worked out again on top of them.
  $effect(() => {
    void app.version;
    if (what.changes.length) void run();
  });

  const outlook = query('cash_outlook', () => ({ business_id, horizon_days: HORIZON }));
  const base = $derived(outlook.data?.state === 'ok' ? outlook.data.data : null);
  const calendar = query('cash_calendar', () =>
    base ? { business_id, start: mondayOf(base.as_of), end: addDays(mondayOf(base.as_of), HORIZON - 1) } : null,
  );
  const assumptions = query('cash_assumptions_list', () => ({ business_id }));
  const trial = $derived(what.changes.length ? (what.result?.scenario ?? null) : null);
  const shownOutlook = $derived(trial ?? base);
  const weeks = $derived(calendar.data?.weeks ?? []);
  const tight = $derived(weeks.find((w) => w.collision));
  const heavy = $derived(weeks.find((w) => w.outflows_exceed_expected));

  let picked = $state<string | null>((nav.intent as { week?: string } | null)?.week ?? null);
  const week = $derived(weeks.find((w) => w.week_start === picked) ?? tight ?? heavy ?? weeks[0]);
  const sel = $derived(
    Math.max(
      0,
      weeks.findIndex((w) => w === week),
    ),
  );

  const atEnd = (w: WeekSummary) => {
    const days = shownOutlook?.days ?? [];
    return days.find((d) => d.date === w.week_end) ?? days.at(-1);
  };
  const cards = $derived(
    weeks.map((w) => {
      const end = atEnd(w);
      return {
        id: w.week_start,
        label: day(w.week_start),
        out: w.outflows.minor,
        in: w.inflows.minor,
        balance: end?.expected.minor ?? 0,
        low: end?.low.minor ?? 0,
        outText: money(w.outflows, { whole: true }),
        inText: money(w.inflows, { whole: true }),
        balanceText: end ? money(end.expected, { whole: true }) : undefined,
        tight: w.collision,
        note: w.collision
          ? 'due, runs short without estimates'
          : w.outflows_exceed_expected
            ? 'due, more out than in'
            : 'due',
      };
    }),
  );

  // A week can only be worked out under a saved what-if; an unsaved one is said to be left out.
  const openWeek = (start: string, from: HTMLElement) =>
    openLayer(
      from,
      WeekSheet,
      { week: start, scenario: trial ? what.id : null, unsaved: !!trial && !what.id },
      `Week of ${day(start)}`,
    );
  const openDay = (date: string, from: HTMLElement) => openWeek(mondayOf(date), from);

  const headline = $derived(
    tight
      ? `The week of ${day(tight.week_start)} is tight`
      : heavy
        ? `The week of ${day(heavy.week_start)} takes more than it brings`
        : 'The next six weeks are covered',
  );
  const habits = $derived((assumptions.data ?? []).filter((a) => a.kind === 'payment_delay').length);
  const averages = $derived((assumptions.data ?? []).filter((a) => a.kind === 'expected_inflow').length);
  // How many figures fit between the shelf edge and the nested tile.
  const room = $derived(Math.max(1, Math.floor((stage.h - stage.nestH - stage.shelfY - 8) / 56)));
  let assume = $state<HTMLElement>();
</script>

{#if base && calendar.data}
  <div class="focal" style:height="{stage.shelfY}px" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
    {#if stage.w && cards.length}<Weeks
        weeks={cards}
        bind:sel={() => sel, (i) => (picked = weeks[i]?.week_start ?? null)}
        width={stage.w}
        height={stage.shelfY}
        onopen={(w, el) => openWeek(w.id, el)}
      />{/if}
  </div>

  <div class="content" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
    <div class="say">
      <h1>{headline}</h1>
      <p>
        {#if base.lowest_low.low.minor < 0}If only confirmed money arrives, the balance is
          <b class="num">{money(base.lowest_low.low)}</b> on {day(base.lowest_low.date)}.{:else}Lowest balance without
          estimates: <b class="num">{money(base.lowest_low.low)}</b> on {day(base.lowest_low.date)}.{/if}
      </p>
    </div>

    <Panel class="ctl" r={30} fill="var(--glass)" edge="var(--glass-edge)">
      {#if week}
        <div class="ctl-h"><b>{span(week.week_start, week.week_end)}</b></div>
        <p class="num">{money(week.outflows)} out<br />{money(week.inflows)} expected in</p>
        <div class="ctl-b">
          <Button
            size="s"
            tone="dark"
            onclick={(e) => openWeek(week.week_start, e.currentTarget.closest<HTMLElement>('.panel')!)}
          >
            Open week
          </Button>
          <Button size="s" onclick={(e) => openLayer(e.currentTarget, BridgeSheet, {}, 'Where the cash went')}>
            Why it moved
          </Button>
        </div>
      {/if}
    </Panel>

    <div class="figs" style:top="{stage.shelfY + 12}px" style:width="{stage.nestW - 14}px">
      {#if shownOutlook}
        <button onclick={(e) => openDay(shownOutlook.lowest_low.date, e.currentTarget)}>
          <span>Lowest without estimates</span>
          <b class={['num', shownOutlook.lowest_low.low.minor < 0 && 'neg']}>
            {money(shownOutlook.lowest_low.low, { whole: true })}
          </b>
        </button>
        {#if room > 1}<button onclick={(e) => openDay(shownOutlook.lowest_expected.date, e.currentTarget)}>
            <span>Lowest expected, {day(shownOutlook.lowest_expected.date)}</span>
            <b class="num">{money(shownOutlook.lowest_expected.expected, { whole: true })}</b>
          </button>{/if}
        {#if room > 2}<button onclick={(e) => openDay(shownOutlook.as_of, e.currentTarget)}>
            <span>In the bank, {day(shownOutlook.as_of)}</span>
            <b class="num">{money(shownOutlook.opening, { whole: true })}</b>
          </button>{/if}
      {/if}
    </div>

    <div class="path" style:left="{stage.nestW + 12}px" style:top="{stage.shelfY + 12}px">
      <Panel class="pathp" r={36}>
        <BalancePath {base} changed={trial} onopen={openDay} />
      </Panel>
    </div>

    <div class="nest" style:width="{stage.nestW - 14}px" style:height="{stage.nestH - 14}px">
      <Panel class="asm" shape="knob-tr" r={38} bite={68} ring={9} fill="var(--well)" edge="none" bind:el={assume}>
        <h2>Assumptions</h2>
        <p>
          {plural(averages, 'money-in estimate')} and {plural(habits, 'payment habit')}. Change any of them.
        </p>
        <div class="go">
          <Button size="s" onclick={() => openLayer(assume!, AssumptionsSheet, {}, 'Assumptions')}>Review</Button>
        </div>
      </Panel>
      <div class="kn">
        <Orb
          size={58}
          tone="dark"
          label="Open assumptions"
          onclick={() => openLayer(assume!, AssumptionsSheet, {}, 'Assumptions')}
        />
      </div>
    </div>
  </div>

  <div class="aside cash-aside" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
    <ScenarioPanel asOf={base.as_of} />
    <CanPay asOf={base.as_of} />
  </div>
{:else}
  <div class="content" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
    <h1 class="statement">
      {outlook.error || calendar.error
        ? 'The calendar could not be built'
        : outlook.data?.state === 'not_available'
          ? 'No balance to start from yet'
          : 'Cash calendar'}
    </h1>
    <div class="fail">
      {#if outlook.data?.state === 'not_available'}<Missing reason={outlook.data.reason} needs={outlook.data.needs} />
      {:else if outlook.error || calendar.error}<p role="alert">{(outlook.error ?? calendar.error)?.message}</p>{/if}
    </div>
  </div>
{/if}

<style>
  .say {
    position: absolute;
    left: 32px;
    top: 82px;
    width: min(calc(100% - 340px), 440px);
    pointer-events: none;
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
    font-size: 0.9375rem;
    line-height: 1.35;
    max-width: 36ch;
  }
  .content :global(.ctl) {
    position: absolute;
    right: 22px;
    top: 80px;
    width: 250px;
    padding: 17px 18px;
  }
  .ctl-h b {
    font-size: var(--t-lead);
    font-weight: 600;
    letter-spacing: -0.02em;
  }
  .content :global(.ctl p) {
    font-size: var(--t-label);
    color: var(--ink-2);
    margin-top: 2px;
  }
  .ctl-b {
    display: flex;
    gap: 6px;
    margin-top: 12px;
  }
  .ctl-b :global(.btn) {
    flex: 1;
    padding: 0 6px;
  }
  .figs {
    position: absolute;
    left: 12px;
    display: grid;
    gap: 4px;
  }
  .figs button {
    display: grid;
    padding: 4px 16px;
    height: 52px;
    border-radius: 18px;
    align-content: center;
  }
  .figs button:hover {
    background: color-mix(in srgb, var(--pearl) 45%, transparent);
  }
  .figs span {
    font-size: var(--t-label);
    color: var(--ink-2);
    line-height: 1.2;
    white-space: nowrap;
  }
  .figs b {
    font-size: var(--t-figure);
    font-weight: 600;
    letter-spacing: -0.032em;
    line-height: 1.15;
  }
  .neg {
    color: var(--st-late);
  }
  .path {
    position: absolute;
    right: 14px;
    bottom: 14px;
  }
  .path :global(.pathp) {
    height: 100%;
    padding: 16px 18px 12px;
  }
  .nest {
    position: absolute;
    left: 4px;
    bottom: 3px;
  }
  .nest :global(.asm) {
    height: 100%;
    padding: 20px;
    display: flex;
    flex-direction: column;
  }
  .nest h2 {
    font-size: 1.1875rem;
    font-weight: 600;
    letter-spacing: -0.025em;
    max-width: calc(100% - 56px);
    overflow-wrap: break-word;
  }
  .nest :global(.asm p) {
    margin-top: 14px;
    font-size: var(--t-label);
    color: var(--ink-3);
    line-height: 1.35;
  }
  .go {
    margin-top: auto;
  }
  .kn {
    position: absolute;
    right: 0;
    top: 0;
  }
  .cash-aside {
    grid-template-rows: auto auto;
    align-content: start;
    overflow-y: auto;
    scrollbar-width: none;
    gap: 12px;
  }
  .fail {
    position: absolute;
    left: 32px;
    top: 210px;
    color: var(--ink-2);
  }
  @container room (max-width:860px) {
    .content :global(.ctl) {
      width: 226px;
    }
    .say {
      width: calc(100% - 290px);
    }
    h1 {
      font-size: 2.5rem;
    }
  }
  @container room (max-width:1090px) {
    .cash-aside {
      grid-template-columns: 1fr 1fr;
      grid-template-rows: auto;
      padding: 0 10px 14px;
      overflow: visible;
    }
  }
</style>
