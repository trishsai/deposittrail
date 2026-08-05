<script lang="ts">
  import { fade } from 'svelte/transition';
  import { tick } from 'svelte';
  import type { RouteSummary } from '../../lib/api/types';
  import { openDrill, openRef, surface } from '../../lib/evidence/open';
  import { count, day, money, plural } from '../../lib/format';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { nav } from '../../lib/stage/navigate.svelte';
  import { stage } from '../../lib/stage/geometry.svelte';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem } from '../../lib/state/toast.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Orb from '../../lib/ui/Orb.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import RouteFan from '../../lib/ui/RouteFan.svelte';
  import RouteLine from '../../lib/ui/RouteLine.svelte';
  import { broken, routeTitle } from '../../lib/ui/route';
  import QueueRow from './QueueRow.svelte';
  import RouteList from './RouteList.svelte';

  const id = () => (app.business ? { business_id: app.business.id } : null);
  const queue = query('exceptions_list', () => app.business && { business_id: app.business.id, status: 'open' });
  const unmatched = query(
    'unmatched_list',
    () => app.business && { business_id: app.business.id, side: 'bank_deposits' },
  );
  const latest = query('transactions_list', () => app.business && { business_id: app.business.id, page: { limit: 1 } });
  const rules = query('match_rules_list', id);

  let selection = $state.raw<RouteSummary | null>(null);
  const route = $derived(selection?.route);
  let focus = $state(0);
  $effect(() => {
    if (route)
      focus = Math.max(
        0,
        route.links.findIndex((l) => broken(l) || l.state === 'in_transit') + 1 || route.stages.length - 1,
      );
  });

  // What waits for the owner. Nothing here adds or subtracts: each number is a count the
  // engine gave. `unexplained` stays unknown until the engine separates deposits with a
  // suggestion from deposits with none.
  const counts = query('routes_list', () => app.business && { business_id: app.business.id, page: { limit: 1 } });
  const inState = (s: string) => counts.data?.counts.find((c) => c.state === s)?.count ?? 0;
  const status = $derived({
    missing: inState('missing'),
    unexplained: null as number | null,
    suggested: inState('uncertain'),
  });
  let filter = $state('decide');
  const deposits = $derived(unmatched.data?.total_count ?? 0);
  const through = $derived(latest.data?.rows[0]?.date);
  const needs = $derived(
    [
      {
        n: status.missing,
        text: status.missing === 1 ? 'One payout has not arrived' : `${count(status.missing)} payouts have not arrived`,
        filter: 'missing',
      },
      {
        n: status.unexplained ?? 0,
        text:
          status.unexplained === 1
            ? 'One deposit nothing explains'
            : `${count(status.unexplained ?? 0)} deposits nothing explains`,
        filter: 'all',
      },
      {
        n: status.suggested,
        text:
          status.suggested === 1
            ? 'One suggested match to confirm'
            : `${count(status.suggested)} suggested matches to confirm`,
        filter: 'uncertain',
      },
    ].filter((x) => x.n > 0),
  );
  const statement = $derived(!counts.data ? '' : (needs[0]?.text ?? 'Every deposit is explained'));
  async function openSheet(from: HTMLElement, which: 'queue' | 'rules') {
    try {
      const view = which === 'queue' ? await import('./QueueSheet.svelte') : await import('./RulesSheet.svelte');
      openLayer(from, view.default, {}, which === 'queue' ? 'Review queue' : 'Matching rules');
    } catch (e) {
      problem(e);
    }
  }

  // "Show the queue": on a small window it sits below, so scroll to it; either way, focus it.
  let queueBox: HTMLElement | undefined = $state(),
    wanted = $state(false);
  $effect(() => {
    if ((nav.intent as { queue?: boolean } | null)?.queue) wanted = true;
  });
  $effect(() => {
    if (!wanted || !queueBox || !queue.data) return;
    wanted = false;
    void tick().then(() => {
      queueBox?.scrollIntoView({ block: 'nearest' });
      queueBox?.querySelector<HTMLElement>('.q button')?.focus({ preventScroll: true });
      queueBox?.classList.add('called');
    });
  });
  const items = $derived(queue.data?.rows ?? []);
  const loose = $derived(unmatched.data?.rows.slice(0, 2) ?? []);
</script>

{#if route}
  <div class="focal" style:height="{stage.shelfY}px" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
    {#if stage.w}<RouteFan
        stages={route.stages}
        links={route.links}
        bind:focus
        width={stage.w}
        height={stage.shelfY}
        onopen={(s, el) =>
          openRef(el, s.ref && s.stage !== 'sale' && s.stage !== 'processor' ? s.ref : route.ref, routeTitle(route))}
      />{/if}
  </div>
{/if}

<div class="content" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
  {#if stage.w && route}<RouteLine
      stages={route.stages}
      links={route.links}
      {focus}
      width={stage.w}
      height={stage.shelfY}
    />{/if}
  <header class="top">
    <Button size="s" onclick={(e) => openSheet(surface(e), 'queue')}>Review queue</Button>
    <Button size="s" onclick={(e) => openSheet(surface(e), 'rules')}>Matching rules</Button>
  </header>
  <div class="say">
    <h1>{statement}</h1>
    {#if counts.data}
      <ul>
        {#each needs.slice(1) as x (x.filter)}<li>
            <button class="door" onclick={() => (filter = x.filter)}>{x.text}</button>
          </li>{/each}
        {#if deposits && unmatched.data?.total}<li>
            <button
              class="door"
              onclick={(e) =>
                openDrill(
                  surface(e),
                  { op: 'unmatched_list', args: { business_id: app.business!.id, side: 'bank_deposits' } },
                  'Money in without a match',
                )}
            >
              {money(unmatched.data.total)} without a confirmed match
            </button>
          </li>{/if}
      </ul>
      <p>
        {through
          ? `Bank records through ${day(through, app.business?.as_of_date ?? undefined)}.`
          : latest.data
            ? 'No bank records yet.'
            : ''}
      </p>
    {/if}
    {#if counts.error || unmatched.error}<p role="alert">{(counts.error ?? unmatched.error)!.message}</p>{/if}
  </div>

  {#if route}
    <Panel class="ctl" r={28} fill="var(--glass)" edge="var(--glass-edge)">
      <b class="ttl">{routeTitle(route)}</b>
      <span class="sub num">{money(route.amount)}, {day(route.date, app.business?.as_of_date ?? undefined)}</span>
      <Button size="s" tone="dark" onclick={(e) => openRef(surface(e, '.panel'), route.ref, routeTitle(route))}>
        Follow the money
      </Button>
    </Panel>
  {/if}

  <RouteList bind:selection bind:filter shelfTop={stage.shelfY} listLeft={stage.nestW + 20} />

  <div class="nest" style:width="{stage.nestW - 14}px" style:height="{stage.nestH - 14}px">
    <Panel class="rules" shape="knob-tr" r={38} bite={64} ring={9} fill="var(--well)" edge="none">
      <h2>Learned rules</h2>
      {#if rules.data?.length}
        <ul>
          {#each rules.data.slice(0, 2) as r (r.id)}<li class={{ off: !r.enabled }}>
              {r.name}{r.enabled ? '' : ' (off)'}
            </li>{/each}
        </ul>
        <p>{plural(rules.data.length, 'rule')}</p>
      {:else if rules.data}
        <p class="empty">None yet. Confirm a suggestion and choose to remember it.</p>
      {/if}
    </Panel>
    <div class="kn">
      <Orb
        size={54}
        tone="dark"
        label="Open matching rules"
        onclick={(e: MouseEvent) => openSheet(surface(e), 'rules')}
      />
    </div>
  </div>
</div>

<div class="aside" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
  <div class="queue" bind:this={queueBox}>
    <div class="nh">
      <h2>To review</h2>
      <button onclick={(e) => openSheet(surface(e, '.queue'), 'queue')}>
        {queue.data ? `${plural(queue.data.total_count, 'item')}, see all` : 'See all'}
      </button>
    </div>
    <div class="q">
      {#each items.slice(0, 40) as e, i (e.id)}<button
          class="qr"
          onclick={(ev) => openRef(ev.currentTarget, e.ref, e.title)}
        >
          <QueueRow item={e} plain={i > 2} />
        </button>{:else}
        {#if queue.data}<p class="clear">Nothing needs a decision right now.</p>{:else if queue.error}<p
            class="clear"
            role="alert"
          >
            {queue.error.message}
          </p>{/if}
      {/each}
    </div>
  </div>
  <Panel class="loose" r={36} ring={7} fill="var(--well-2)" edge="none">
    <div class="lh">
      <h2>Unmatched transfers</h2>
      <Orb
        size={34}
        label="Open every unmatched transfer"
        onclick={(e: MouseEvent) =>
          openDrill(
            surface(e, '.panel'),
            { op: 'unmatched_list', args: { business_id: app.business!.id, side: 'bank_deposits' } },
            'Money in without a match',
          )}
      />
    </div>
    {#each loose as r (r.ref.id)}
      <button class="ln" onclick={(e) => openRef(e.currentTarget, r.ref, r.description)}>
        <span><b>{r.description}</b><small>{r.date ? day(r.date) : ''}</small></span>
        <b class="num">{money(r.amount)}</b>
      </button>
    {:else}{#if unmatched.data}<p class="clear">Every transfer is matched.</p>{/if}{/each}
  </Panel>
</div>

<style>
  .top {
    position: absolute;
    left: 22px;
    right: 22px;
    top: 14px;
    display: flex;
    justify-content: space-between;
  }
  .top :global(.btn) {
    box-shadow: none;
  }
  .say {
    position: absolute;
    left: 32px;
    top: 80px;
    width: min(calc(100% - 320px), 440px);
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
    margin-top: 10px;
    color: var(--ink-2);
    font-size: 0.9375rem;
    line-height: 1.4;
  }
  .say ul {
    margin-top: 10px;
    display: grid;
    justify-items: start;
    gap: 3px;
    font-size: 0.9375rem;
  }
  .say ul + p {
    margin-top: 6px;
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .door {
    text-decoration: underline;
    text-decoration-color: var(--ink-faint);
    text-underline-offset: 3px;
  }
  .content :global(.ctl) {
    position: absolute;
    right: 22px;
    top: 72px;
    width: 248px;
    padding: 15px 17px 15px;
    display: grid;
    justify-items: start;
    gap: 3px;
  }
  .ttl {
    font-size: 0.9375rem;
    font-weight: 600;
    letter-spacing: -0.015em;
    line-height: 1.22;
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .sub {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .content :global(.ctl .btn) {
    margin-top: 8px;
    box-shadow: none;
  }
  .nest {
    position: absolute;
    left: 4px;
    bottom: 3px;
  }
  .nest :global(.rules) {
    height: 100%;
    padding: 18px 18px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    overflow: hidden;
  }
  .nest h2 {
    font-size: 1.0625rem;
    max-width: calc(100% - 60px);
  }
  .nest ul {
    display: grid;
    gap: 6px;
    margin-top: 14px;
  }
  .nest li {
    font-size: var(--t-label);
    line-height: 1.3;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .nest li.off {
    color: var(--ink-3);
  }
  .nest p {
    font-size: var(--t-label);
    color: var(--ink-3);
    margin-top: auto;
    line-height: 1.35;
  }
  .nest .empty {
    margin-top: 16px;
  }
  .kn {
    position: absolute;
    right: 0;
    top: 0;
  }
  h2 {
    font-size: 1.125rem;
    font-weight: 600;
    letter-spacing: -0.025em;
    line-height: 1.25;
  }
  .aside {
    grid-template-rows: minmax(0, 1fr) auto;
  }
  .queue {
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--ring);
    border-radius: 44px;
    margin: 0 -7px;
    padding: 16px 7px 7px;
    transition: box-shadow var(--d-move) ease;
  }
  .queue:focus-within {
    box-shadow: 0 0 0 1.5px var(--line);
  }
  .nh {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 8px;
    padding: 0 18px 10px;
  }
  .nh button {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .q {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: grid;
    gap: 5px;
    grid-auto-rows: 66px;
    align-content: start;
    border-radius: 30px;
    overscroll-behavior: contain;
    scrollbar-width: none;
    padding: 2px;
    mask-image: linear-gradient(to bottom, #000 calc(100% - 26px), transparent);
  }
  .qr {
    border-radius: 26px;
    min-width: 0;
  }
  .qr:focus-visible {
    outline-offset: -2px;
  }
  .aside :global(.loose) {
    padding: 16px 20px 14px;
  }
  .lh {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    margin-bottom: 4px;
  }
  .ln {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 44px;
    border-top: 1px solid var(--line);
  }
  .ln span {
    display: grid;
    min-width: 0;
  }
  .ln span b {
    font-weight: 540;
    font-size: var(--t-label);
    overflow-wrap: anywhere;
    line-height: 1.25;
  }
  .ln small {
    font-size: var(--t-micro);
    color: var(--ink-3);
  }
  .ln > b {
    font-weight: 600;
    white-space: nowrap;
  }
  .clear {
    color: var(--ink-2);
    padding: 14px 16px;
    font-size: var(--t-label);
  }
  @container room (max-width:1090px) {
    .aside {
      grid-template: 'a b' auto / 1.2fr 1fr;
      padding: 0 10px 14px;
    }
    .queue {
      grid-area: a;
      height: 420px;
    }
    .aside :global(.loose) {
      grid-area: b;
      align-self: start;
    }
  }
  @container room (max-width:860px) {
    .content :global(.ctl) {
      width: 214px;
    }
    .say {
      width: calc(100% - 270px);
    }
  }
</style>
