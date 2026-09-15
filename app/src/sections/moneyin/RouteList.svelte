<script lang="ts">
  // Every money-in route, newest first: filter, search, move the selection, open the trail.
  import { call, ApiError } from '../../lib/api/client';
  import type { PeriodKind, RouteList, RouteSummary, StageState } from '../../lib/api/types';
  import { openRef } from '../../lib/evidence/open';
  import { count, day, money } from '../../lib/format';
  import { app } from '../../lib/state/app.svelte';
  import State from '../../lib/ui/State.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import VirtualList from '../../lib/ui/VirtualList.svelte';
  import { routeTitle, stateName } from '../../lib/ui/route';
  import MiniRoute from './MiniRoute.svelte';
  import { untrack } from 'svelte';

  let {
    selection = $bindable(),
    filter = $bindable('decide'),
    shelfTop,
    listLeft,
  }: { selection: RouteSummary | null; filter?: string; shelfTop: number; listLeft: number } = $props();

  const names: Record<StageState, string> = {
    uncertain: 'Needs your call',
    missing: 'Unmatched',
    in_transit: 'On the way',
    partial: 'Partly explained',
    matched: 'Matched',
  };
  // "To decide" is every route that waits for the owner: nothing arrived, or a match to confirm.
  const DECIDE: StageState[] = ['missing', 'partial', 'uncertain'];
  let processor = $state(''),
    period = $state<PeriodKind | ''>(''),
    search = $state('');
  let page = $state.raw<RouteList | null>(null),
    rows = $state.raw<RouteSummary[]>([]),
    error = $state(''),
    at = $state(0),
    turn = 0,
    busy = false;

  async function load(cursor: string | null) {
    if (cursor && busy) return;
    busy = true;
    const mine = cursor ? turn : ++turn;
    try {
      const ask = (state: string, cursor: string | null) =>
        call('routes_list', {
          business_id: app.business!.id,
          state: state === 'all' ? null : (state as StageState),
          processor_id: processor ? +processor : null,
          period: period ? { kind: period, anchor: app.business!.as_of_date } : null,
          search: search.trim() || null,
          page: { cursor, limit: 100 },
        });
      // Missing and partly explained come first and are few; suggestions page in after them.
      let r: RouteList;
      if (filter !== 'decide') r = await ask(filter, cursor);
      else if (cursor) r = await ask('uncertain', cursor);
      else {
        const [first, second, rest] = await Promise.all(DECIDE.map((s) => ask(s, null)));
        r = { ...rest!, rows: [...first!.rows, ...second!.rows, ...rest!.rows] };
      }
      if (mine !== turn) return;
      rows = cursor ? [...rows, ...r.rows] : r.rows;
      page = r;
      error = '';
      if (!cursor) {
        // Keep the same route selected if it is still there; otherwise the first one that needs a look.
        const keep =
          selection &&
          rows.findIndex(
            (x) => x.route.ref.id === selection!.route.ref.id && x.route.ref.kind === selection!.route.ref.kind,
          );
        const first = rows.findIndex((x) => x.route.state === 'missing');
        const unsure = rows.findIndex((x) => x.route.state === 'uncertain');
        at = keep != null && keep >= 0 ? keep : first >= 0 ? first : Math.max(0, unsure);
        selection = rows[at] ?? null;
      }
    } catch (e) {
      if (mine === turn) error = e instanceof ApiError ? e.message : String(e);
    } finally {
      busy = false;
    }
  }
  $effect(() => {
    void [filter, processor, period, search, app.version];
    untrack(() => void load(null));
  });
  $effect(() => {
    const r = rows[at];
    if (r) untrack(() => (selection = r));
  });

  const total = (s: StageState) => page?.counts.find((c) => c.state === s)?.count ?? 0;
  const options = $derived([
    { id: 'decide', label: page ? `To decide ${count(DECIDE.reduce((n, s) => n + total(s), 0))}` : 'To decide' },
    ...(['uncertain', 'missing', 'in_transit', 'partial', 'matched'] as StageState[])
      .map((s) => ({ s, n: page?.counts.find((c) => c.state === s)?.count ?? 0 }))
      .filter((o) => o.n || filter === o.s)
      .map((o) => ({ id: o.s, label: `${names[o.s]} ${count(o.n)}` })),
    { id: 'all', label: 'All' },
  ]);
  const filtering = $derived(filter !== 'all' || !!processor || !!period || !!search.trim());
  const clear = () => {
    filter = 'all';
    processor = '';
    period = '';
    search = '';
  };
  const asOf = $derived(app.business?.as_of_date ?? undefined);
  // "Payment from Fernhill Hotel" with "Fernhill Hotel" below says the name twice and wraps.
  const direct = (r: RouteSummary) => routeTitle(r.route) === `Payment from ${r.processor_label}`;
</script>

<div class="pills" style:top="{shelfTop + 18}px">
  <Segmented size="s" label="Filter by state" {options} bind:value={filter} />
</div>
<div class="col" style:top="{shelfTop + 60}px" style:left="{listLeft}px">
  <div class="tools">
    <label class="tool grow">
      <span class="vh">Search routes</span><input
        autocomplete="off"
        class="field"
        type="search"
        placeholder="Search routes"
        bind:value={search}
      />
    </label>
    <label class="tool">
      <span class="vh">Processor</span><select class="field" bind:value={processor}>
        <option value="">All sources</option>
        {#each app.detail?.processors ?? [] as p (p.id)}<option value={String(p.id)}>{p.name}</option>{/each}
      </select>
    </label>
    <label class="tool">
      <span class="vh">Period</span><select class="field" bind:value={period}>
        <option value="">All time</option>
        <option value="month">This month</option>
        <option value="last30">Last 30 days</option>
        <option value="last90">Last 90 days</option>
        <option value="quarter">This quarter</option>
      </select>
    </label>
  </div>
  <div class="body">
    {#if error}<p class="note" role="alert">{error}</p>
    {:else if page && !rows.length}
      <div class="note">
        {#if filter === 'decide' && !processor && !period && !search.trim()}<p>Nothing waits for your decision.</p>
          <button class="press" onclick={() => (filter = 'all')}>Show all routes</button>
        {:else if filtering}<p>No route matches these filters.</p>
          <button class="press" onclick={clear}>Show all routes</button>
        {:else}<p>No money in yet. Import a bank export to see where it came from.</p>{/if}
      </div>
    {:else if page}
      <VirtualList
        count={rows.length}
        rowHeight={56}
        bind:selected={at}
        label="Money in routes. Press Enter to follow the money."
        onopen={(i, el) => {
          const r = rows[i]!.route;
          void openRef(el, r.ref, routeTitle(r));
        }}
        onend={() => page?.next_cursor && void load(page.next_cursor)}
      >
        {#snippet row(i: number, on: boolean)}
          {const r = $derived(rows[i]!)}
          <div class={['rt hov', on && 'on']}>
            <MiniRoute stages={r.route.stages} links={r.route.links} />
            <span class="name">
              <b title={routeTitle(r.route)}>{direct(r) ? r.processor_label : routeTitle(r.route)}</b>
              <small>{day(r.route.date, asOf)}, {direct(r) ? 'customer payment' : r.processor_label}</small>
            </span>
            <span class="st">
              {#if r.route.state !== 'matched'}<State state={r.route.state} label={stateName(r.route)} />{:else}<span
                  class="vh"
                >
                  Matched
                </span>{/if}
            </span>
            <span class="amt">
              <b class="num">{money(r.route.amount)}</b>
              {#if r.difference.minor && r.difference.minor !== r.route.amount.minor}<small class="num">
                  {money(r.difference)} unexplained
                </small>{/if}
            </span>
          </div>
        {/snippet}
      </VirtualList>
    {/if}
  </div>
</div>

<style>
  .pills {
    position: absolute;
    left: 20px;
    right: 16px;
    display: flex;
    flex-wrap: wrap;
    z-index: 1;
  }
  .col {
    position: absolute;
    right: 14px;
    bottom: 12px;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    gap: 8px;
    container: list / inline-size;
  }
  .tools {
    display: flex;
    gap: 6px;
    min-width: 0;
  }
  .tool {
    flex: none;
    display: flex;
    min-width: 0;
  }
  .tool:not(.grow) {
    flex: 0 1 auto;
    max-width: 170px;
  }
  .grow {
    flex: 1 1 110px;
  }
  .body {
    min-height: 0;
  }
  .rt {
    display: grid;
    grid-template-columns: 72px minmax(0, 1fr) 128px 118px;
    align-items: center;
    gap: 10px;
    height: 100%;
    padding: 0 16px;
    border-radius: 18px;
    background: color-mix(in srgb, var(--pearl) 46%, transparent);
  }
  .rt.on {
    background: var(--pearl);
    color: var(--on-pearl);
    box-shadow: var(--sh-lift);
  }
  .name,
  .amt {
    min-width: 0;
    display: grid;
    line-height: 1.25;
  }
  .name b {
    font-weight: 560;
    font-size: var(--t-label);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  small {
    font-size: var(--t-micro);
    color: var(--ink-3);
    white-space: nowrap;
  }
  .rt.on small,
  :global([data-theme='dark']) .rt small {
    color: var(--ink-2);
  }
  .amt {
    text-align: right;
  }
  .amt b {
    font-weight: 600;
    white-space: nowrap;
  }
  .note {
    padding: 14px 10px;
    color: var(--ink-2);
    display: grid;
    justify-items: start;
    gap: 8px;
  }
  .note button {
    height: 34px;
    padding: 0 14px;
    border-radius: 99px;
    background: var(--pearl);
    color: var(--on-pearl);
    font-weight: 560;
  }
  @container list (max-width: 520px) {
    .rt {
      grid-template-columns: minmax(0, 1fr) auto;
      gap: 8px;
      padding: 0 12px;
    }
    .rt :global(svg),
    .st {
      display: none;
    }
    .tools {
      flex-wrap: wrap;
    }
  }
</style>
