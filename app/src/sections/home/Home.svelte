<script lang="ts" module>
  // The last overview, so coming back shows it at once while the fresh one is worked out.
  let seen: import('../../lib/api/types').Dashboard | null = null;
</script>

<script lang="ts">
  import { fade } from 'svelte/transition';
  import type { CashBucket, CategorySpend, PriorityItem, RecordRef, RouteStage, SparkPoint } from '../../lib/api/types';
  import { catColor } from '../../lib/design/category';
  import { openDrill, openRef, surface } from '../../lib/evidence/open';
  import { axis, count, day, figure, money, monthName, percent, plural, span, stamp } from '../../lib/format';
  import { goto } from '../../lib/stage/navigate.svelte';
  import { stage } from '../../lib/stage/geometry.svelte';
  import { app } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import FineBars from '../../lib/ui/FineBars.svelte';
  import Gauge from '../../lib/ui/Gauge.svelte';
  import Micro from '../../lib/ui/Micro.svelte';
  import Missing from '../../lib/ui/Missing.svelte';
  import Orb from '../../lib/ui/Orb.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import RouteFan from '../../lib/ui/RouteFan.svelte';
  import RouteLine from '../../lib/ui/RouteLine.svelte';
  import SatinRow from '../../lib/ui/SatinRow.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import { openBrief } from '../../lib/brief/open';
  import { fitLines } from '../../lib/ui/fit';
  import { routeTitle } from '../../lib/ui/route';
  import { rowWords } from './words';
  import Empty from './Empty.svelte';

  const q = query('dashboard_get', () => (app.business ? { business_id: app.business.id } : null));
  const empty = $derived(!!app.detail && !Object.values(app.detail.data).some(Boolean));
  const d = $derived(q.data ?? (seen?.business_id === app.business?.id ? seen : null));
  $effect(() => {
    if (q.data) seen = q.data;
  });

  // Money route: the focal object. Opens on the first link that does not hold.
  let at = $state(0),
    focus = $state(0);
  // The first route shown is the one the headline is about.
  const about = $derived.by(() => {
    const q = d?.headline.drill.args as { query?: { refs?: RecordRef[] } } | undefined;
    return q?.query?.refs ?? [];
  });
  const listed = $derived(d?.money_route.state === 'ok' ? d.money_route.data.candidates : []);
  const same = (a: RecordRef, b: RecordRef) => a.kind === b.kind && a.id === b.id;
  const named = $derived.by(() => {
    if (d?.headline.reason_codes[0] === 'unexplained_deposits')
      return listed.find((r) => r.state === 'uncertain' || r.state === 'partial');
    return listed.find((r) => about.some((a) => same(a, r.ref)));
  });
  // A headline older than the six newest routes still gets its own.
  const older = query('route_get', () =>
    app.business && !named && about[0] && d?.headline.reason_codes[0] === 'missing_payout'
      ? { business_id: app.business.id, ref: about[0] }
      : null,
  );
  const routes = $derived.by(() => {
    const first = named ?? (about[0] && older.data && same(older.data.ref, about[0]) ? older.data.route : undefined);
    return first ? [first, ...listed.filter((r) => !same(r.ref, first.ref))] : listed;
  });
  let sayH = $state(160),
    ctlH = $state(130);
  const clear = $derived(Math.max(82 + sayH, 80 + ctlH) + 16);
  const route = $derived(routes[at] ?? routes[0]);
  const title = $derived(route ? routeTitle(route) : '');
  $effect(() => {
    if (route) focus = Math.max(0, route.links.findIndex((l) => l.state !== 'matched') + 1 || route.stages.length - 1);
  });
  const follow = (from: HTMLElement, s?: RouteStage) => {
    if (route) void openRef(from, s?.ref && s.stage !== 'sale' && s.stage !== 'processor' ? s.ref : route.ref, title);
  };

  // What customers owe past its date, and how many review items are really open.
  const recv = query('receivables_overview', () => (app.business ? { business_id: app.business.id } : null));
  const overdue = $derived(recv.data?.state === 'ok' ? recv.data.data : null);
  const review = query(
    'exceptions_list',
    () => app.business && { business_id: app.business.id, status: 'open', page: { limit: 1 } },
  );
  const open = $derived(review.data?.total_count);

  // One category at a time tints the workspace.
  let picked = $state<number | null>(null),
    months = $state('12');
  const spend = $derived(d?.money_out_by_category.state === 'ok' ? d.money_out_by_category.data : []);
  const cat = $derived(spend.find((s) => s.category.ref.id === picked));
  const lead = $derived(cat ?? spend[0]),
    second = $derived(spend.find((s) => s !== lead));
  $effect(() => {
    stage.tint = cat ? catColor(cat.category) : null;
  });

  const buckets = $derived.by((): CashBucket[] => {
    if (d?.cash_movement.state !== 'ok') return [];
    const m = d.cash_movement.data;
    return months === '3' ? m.months3 : months === '6' ? m.months6 : m.months12;
  });
  const bars = $derived.by(() => {
    if (!d) return [];
    if (!cat)
      return buckets.map((b) => ({
        id: b.start,
        label: b.label.slice(0, 3),
        value: b.in.minor,
        display: money(b.in, { whole: true }),
        current: b.is_current,
      }));
    // Category history has six points, one per period, ending now.
    const tail = buckets.slice(-cat.sparkline.length),
      from = cat.sparkline.length - tail.length;
    return tail.map((b, i) => {
      const v = cat.sparkline[from + i] ?? 0;
      return {
        id: b.start,
        label: b.label.slice(0, 3),
        value: v,
        display: money({ minor: v, currency: d.currency }, { whole: true }),
        current: b.is_current,
      };
    });
  });

  const spark = (p: SparkPoint[]) => p.slice(-18).map((x) => Math.abs(x.value_minor));
  const recent = (p: SparkPoint[]) => {
    const n = Math.min(18, p.length);
    return Array.from({ length: Math.min(6, n) }, (_, i) => n - 1 - i);
  };

  const tone = (p: PriorityItem) => (p.severity === 'urgent' ? 'gold' : p.severity === 'soon' ? 'mist' : 'graphite');
  const icons: Partial<Record<PriorityItem['kind'], string>> = {
    duplicate_bill: 'invoice',
    duplicate_charge: 'repeat',
    missing_credit: 'invoice',
    price_increase: 'flour',
    new_fee: 'fees',
    fee_increase: 'fees',
    overdue_invoice: 'invoice',
    broken_promise: 'clock',
    bill_due: 'calendar',
    subscription_increase: 'repeat',
    chargeback_deadline: 'dispute',
    unusual_chargeback: 'dispute',
    collision_week: 'calendar',
    needs_review: 'records',
  };
  const pick = (c: CategorySpend) => (picked = picked === c.category.ref.id ? null : c.category.ref.id);
  const cashShare = $derived.by(() => {
    if (d?.cash_available.state !== 'ok' || d.due_soon.state !== 'ok') return 1;
    const have = Math.max(0, d.cash_available.data.amount.minor),
      owe = d.due_soon.data.amount.minor;
    return have + owe ? have / (have + owe) : 1;
  });
</script>

{#if empty}
  <Empty />
{:else if d}
  {#if route}
    <div class="focal" style:height="{stage.shelfY}px" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
      {#if stage.w}{#key route.ref.id}<RouteFan
            stages={route.stages}
            links={route.links}
            bind:focus
            width={stage.w}
            height={stage.shelfY}
            {clear}
            onopen={(s, el) => follow(el, s)}
          />{/key}{/if}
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
      <Button size="s" onclick={(e) => openBrief(surface(e))}>Morning brief</Button>
      <Button size="s" onclick={() => goto('records')}>Import records</Button>
    </header>
    <div class="say" bind:offsetHeight={sayH}>
      <h1 {@attach fitLines(d.headline.text)}>{d.headline.text}</h1>
      <p>
        {d.freshness.bank_through
          ? `Bank records through ${day(d.freshness.bank_through, d.as_of)}`
          : 'No bank records yet'}.<br />{d.freshness.last_import_at
          ? `Last import ${stamp(d.freshness.last_import_at)}`
          : 'Nothing imported yet'}.
      </p>
    </div>

    <div class="ctlbox" bind:offsetHeight={ctlH}>
      <Panel class="ctl" r={30} fill="var(--glass)" edge="var(--glass-edge)">
        {#if route}
          <div class="ctl-h">
            <b>{title}</b>
            <span class="num">{Math.min(at, routes.length - 1) + 1} of {routes.length}</span>
          </div>
          <p class="ctl-s num">
            {money(route.amount)}{route.state === 'missing' || route.state === 'in_transit'
              ? ' expected '
              : ' on '}{day(route.date, d.as_of)}
          </p>
          <div class="ctl-b">
            <Button size="s" tone="dark" onclick={(e) => follow(surface(e, '.panel'))}>Follow the money</Button>
            <Button size="s" disabled={routes.length < 2} onclick={() => (at = (at + 1) % routes.length)}>Next</Button>
          </div>
        {:else if d.money_route.state === 'not_available'}<Missing
            reason={d.money_route.reason}
            needs={d.money_route.needs}
          />{/if}
      </Panel>
    </div>

    {#if route}
      {const sold = $derived(route.stages[0])}{const landed = $derived(route.stages.at(-1))}
      <div class="flank l" style:top="{stage.shelfY - 66}px">
        {sold?.title}<br /><span class="num">{sold?.amount ? money(sold.amount) : 'No record'}</span>
      </div>
      <div class="flank r" style:top="{stage.shelfY - 66}px">
        Landed<br /><span class="num">{landed?.amount ? money(landed.amount) : 'Not yet'}</span>
      </div>
    {/if}

    <div class="metrics" style:top="{stage.shelfY}px">
      {#if d.coming_in.state === 'ok'}{const m = $derived(d.coming_in.data)}<button
          class="metric"
          onclick={(e) => openDrill(surface(e), m.drill, 'On the way')}
        >
          <span class="ml">On the way</span><b class="num">{money(m.amount, { whole: true })}</b><Micro
            values={spark(m.sparkline)}
            on={recent(m.sparkline)}
          />
        </button>{:else}<div class="metric"><span class="ml">On the way</span><Missing compact reason="" /></div>{/if}
      {#if d.unexplained.state === 'ok'}{const m = $derived(d.unexplained.data)}<button
          class="metric"
          onclick={(e) => openDrill(surface(e), m.drill, 'Unexplained')}
        >
          <span class="ml">Unexplained</span><b class="num">{money(m.amount, { whole: true })}</b><Micro
            values={spark(m.sparkline)}
            on={recent(m.sparkline)}
          />
        </button>{:else}<div class="metric"><span class="ml">Unexplained</span><Missing compact reason="" /></div>{/if}
      {#if d.effective_fee.state === 'ok'}{const m = $derived(d.effective_fee.data)}<button
          class="metric"
          title={m.definition}
          onclick={() => goto('fees')}
        >
          <span class="ml">Card fee rate</span><b class="num">
            {percent(m.rate_ppm)}
          </b>{#if m.previous_rate_ppm != null}<small>
              was {percent(m.previous_rate_ppm)}
            </small>{/if}
        </button>{:else}<div class="metric">
          <span class="ml">Card fee rate</span><Missing compact reason="" />
        </div>{/if}
      {#if overdue}<button
          class="metric"
          onclick={(e) => openDrill(surface(e), overdue.overdue_drill, 'Overdue to you')}
        >
          <span class="ml">Overdue to you</span><b class="num">{money(overdue.overdue_total, { whole: true })}</b>
        </button>{:else}<div class="metric">
          <span class="ml">Overdue to you</span>{#if recv.data}<Missing compact reason="" />{/if}
        </div>{/if}
    </div>

    <div class="lower" style:left="{stage.nestW + 18}px" style:top="{stage.shelfY + (stage.h < 760 ? 100 : 112)}px">
      <Panel class="score" r={38}>
        {#if d.explained_gauge.state === 'ok'}
          {const g = $derived(d.explained_gauge.data)}
          <div class="ph">
            <div>
              <h2>Deposits explained</h2>
              <p>{monthName(g.period.start)}{g.period.end >= d.as_of ? ' so far' : ''}</p>
            </div>
            <button
              class="badge"
              onclick={(e) => openDrill(surface(e, '.panel'), g.drill, 'Deposits not explained yet')}
            >
              {g.open_count} open
            </button>
          </div>
          <div class="gw">
            <Gauge
              ppm={g.value_ppm}
              label="{Math.floor(g.value_ppm / 1e4)}% of {monthName(g.period.start)} deposits explained"
            />
            <div class="ends">
              <span>0</span><b class="num">
                {money(g.explained, { whole: true })} of {money(g.total, { whole: true })}
              </b><span>100</span>
            </div>
          </div>
          <p class="def">{g.definition}</p>
        {:else}<div class="ph"><h2>Deposits explained</h2></div>
          <Missing reason={d.explained_gauge.reason} needs={d.explained_gauge.needs} />{/if}
      </Panel>
      <Panel class="mini" r={32}>
        <h3>To review</h3>
        <div class="mb">
          <b class="big num">{open ?? ' '}</b><Orb
            label="Open the review queue"
            onclick={() => goto('in', { queue: true })}
          />
        </div>
      </Panel>
      <Panel class="mini" r={32}>
        {#if d.collision_week}{const w = $derived(d.collision_week)}
          <h3>Tight week</h3>
          <p>{span(w.week_start, w.week_end)}</p>
          <div class="mo">
            <Orb label="Open the tight week: {w.summary}" onclick={() => goto('cash', { week: w.week_start })} />
          </div>
        {:else}<h3>No tight weeks</h3>
          <p>In the records so far</p>
          <div class="mo"><Orb label="Open the cash calendar" onclick={() => goto('cash')} /></div>{/if}
      </Panel>
    </div>

    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="nest"
      style:width="{stage.nestW - 14}px"
      style:height="{stage.nestH - 14}px"
      onkeydown={(e) => e.key === 'Escape' && (picked = null)}
    >
      <Panel class="spend" shape="knob-tr" r={38} bite={72} ring={9} fill="var(--well)" edge="none">
        <h2>{cat ? cat.category.name : 'Spending'}</h2>
        {#if lead}
          <p><b>{lead.category.name}</b> is {Math.round(lead.share_ppm / 1e4)}% of<br />money out <b>this month</b></p>
          <div class="chips" role="group" aria-label="Focus a spending category">
            {#each spend.slice(0, 8) as s (s.category.ref.id)}<button
                class={{ on: s === cat }}
                style:--c={catColor(s.category)}
                aria-label={s.category.name}
                title={s.category.name}
                aria-pressed={s === cat}
                onclick={() => pick(s)}
              ></button>{/each}
            {#if cat}<button class="clearpick press" onclick={() => (picked = null)}>Clear</button>{/if}
          </div>
          <div class="swatches" aria-hidden="true">
            {#key lead.category.ref.id}{#if second}<div class="sw b" style:--c={catColor(second.category)}>
                  <span>{second.category.name}</span>
                </div>{/if}
              <div class="sw a" style:--c={catColor(lead.category)}>
                <span>{lead.category.name}</span><b class="num">{money(lead.amount, { whole: true })}</b>
              </div>{/key}
          </div>
        {:else if d.money_out_by_category.state === 'not_available'}<Missing
            reason={d.money_out_by_category.reason}
            needs={d.money_out_by_category.needs}
          />{/if}
      </Panel>
      <div class="kn">
        <Orb
          size={62}
          tone="dark"
          label={cat ? `Open ${cat.category.name} records` : 'Open spending'}
          onclick={(e: MouseEvent) => (cat ? openDrill(surface(e), cat.drill, cat.category.name) : goto('out'))}
        />
      </div>
    </div>
  </div>

  <div class="aside" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
    <div class="cbox">
      <Panel class="chart" shape="knob-tl" r={42} bite={76} ring={7} fill="var(--well)" edge="none">
        <div class={['tint', cat && 'lit']}></div>
        <div class="ch">
          <h2>{cat ? cat.category.name : 'Money in'}</h2>
          <Segmented
            size="s"
            label="Period"
            options={[
              { id: '3', label: '3 months' },
              { id: '6', label: '6 months' },
              { id: '12', label: '1 year' },
            ]}
            bind:value={months}
          />
        </div>
        <div class="plot">
          {#if d.cash_movement.state === 'ok'}<FineBars
              data={bars}
              tint={cat ? catColor(cat.category) : undefined}
              format={(n) => axis(n, d.currency)}
              onselect={(b, el) => {
                const k = buckets.find((x) => x.start === b.id);
                if (k) void openDrill(el, k.drill, k.label);
              }}
            />
          {:else}<Missing reason={d.cash_movement.reason} needs={d.cash_movement.needs} />{/if}
        </div>
      </Panel>
      <div class="ck"><Orb size={66} tone="dark" label="Open money in" onclick={() => goto('in')} /></div>
    </div>
    <Panel class="split" r={42} ring={7} fill="var(--well-2)" edge="none">
      <div class="sp">
        {#if d.cash_available.state === 'ok'}{const c = $derived(d.cash_available.data)}
          <div><span>Available cash</span><b class="num">{money(c.amount, { whole: true })}</b></div>
          <Orb
            size={36}
            label="Open account balances"
            onclick={(e: MouseEvent) => openDrill(surface(e, '.panel'), c.drill, 'Available cash')}
          />
        {:else}<div><span>Available cash</span><Missing compact reason="" /></div>
          <i></i>{/if}
        {#if d.due_soon.state === 'ok'}{const u = $derived(d.due_soon.data)}
          <div><span>Due in {u.window_days} days</span><b class="num">{money(u.amount, { whole: true })}</b></div>
          <Orb
            size={36}
            label="Open what is due"
            onclick={(e: MouseEvent) => openDrill(surface(e, '.panel'), u.drill, 'Due soon')}
          />
        {:else}<div><span>Due soon</span><Missing compact reason="" /></div>
          <i></i>{/if}
      </div>
      <div class="bar" aria-hidden="true"><i style:flex={cashShare}></i><u style:flex={1 - cashShare}></u></div>
    </Panel>
    <div class="next">
      <div class="nh">
        <h2>Review next</h2>
        <button onclick={() => goto('in', { queue: true })}>
          {open === undefined ? 'See all' : `See all ${count(open)}`}
        </button>
      </div>
      <div class="rows">
        {#each d.priority_items.slice(0, 3) as p (p.ref.kind + p.ref.id)}{const w = $derived(rowWords(p))}<SatinRow
            tone={tone(p)}
            icon={icons[p.kind] ?? 'gap'}
            title={w.title}
            sub={w.sub}
            figures={p.figures.map((f) => ({ label: f.label, value: figure(f.value) }))}
            label="{p.title}. {p.reason}"
            onopen={(el) => openRef(el, p.ref, p.title)}
          />
        {:else}<p class="clear">Nothing needs a decision right now.</p>{/each}
      </div>
    </div>
  </div>
{:else if q.error}
  <div class="content" in:fade={{ duration: 260 }}>
    <h1 class="statement">The overview could not be built</h1>
    <p class="fail">{q.error.message}</p>
  </div>
{/if}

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
    top: 82px;
    width: min(500px, calc(100% - 340px));
  }
  h1 {
    font-weight: 600;
    letter-spacing: -0.036em;
    word-spacing: 0.05em;
    line-height: 1.01;
    text-wrap: balance;
  }
  .say p {
    margin-top: 14px;
    color: var(--ink-2);
    font-size: 0.9375rem;
    line-height: 1.35;
  }
  .ctlbox {
    position: absolute;
    right: 22px;
    top: 80px;
    width: 264px;
  }
  .ctlbox :global(.ctl) {
    padding: 17px 18px 16px;
  }
  .ctl-h {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
  }
  .ctl-h b {
    min-width: 0;
    font-size: var(--t-lead);
    font-weight: 600;
    letter-spacing: -0.02em;
    line-height: 1.25;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  .ctl-h span,
  .ctl-s {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .ctl-h span {
    flex: none;
    margin-left: 10px;
    white-space: nowrap;
  }
  .ctl-s {
    margin-top: 2px;
  }
  .ctl-b {
    display: flex;
    gap: 6px;
    margin-top: 15px;
  }
  .ctl-b :global(.btn) {
    box-shadow: none;
  }
  .ctl-b :global(.dark) {
    flex: 1;
    padding: 0;
  }
  .flank {
    position: absolute;
    max-width: 92px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font: 400 0.9375rem/1.32 var(--serif);
    font-weight: 360;
    color: var(--ink);
  }
  .flank span {
    font-size: 0.875rem;
    color: var(--ink-2);
  }
  .flank.l {
    left: 22px;
  }
  .flank.r {
    right: 22px;
    text-align: right;
  }
  .metrics {
    position: absolute;
    left: 14px;
    right: 14px;
    height: 118px;
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    align-items: center;
  }
  .metric {
    position: relative;
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    grid-template-rows: auto auto;
    align-items: end;
    gap: 2px 8px;
    padding: 8px 14px 8px 20px;
    height: 76px;
    align-content: center;
    border-radius: 20px;
  }
  .metric + .metric::before {
    content: '';
    position: absolute;
    left: 0;
    top: 6px;
    bottom: 6px;
    width: 1.5px;
    background: var(--rule);
  }
  .ml {
    grid-column: 1/3;
    font-size: var(--t-body);
    color: var(--ink-2);
  }
  .metric b {
    align-self: last baseline;
    font-size: var(--t-figure);
    font-weight: 600;
    letter-spacing: -0.032em;
    line-height: 1.2;
  }
  .lower {
    position: absolute;
    right: 20px;
    bottom: 18px;
    display: grid;
    grid-template-columns: 1.62fr 1fr;
    grid-template-rows: 1fr 1fr;
    gap: 12px;
  }
  .lower :global(.score) {
    grid-row: 1/3;
    padding: 20px 22px 16px;
    display: flex;
    flex-direction: column;
    container-type: size;
  }
  .ph {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
  }
  h2 {
    font-size: 1.125rem;
    font-weight: 600;
    letter-spacing: -0.025em;
    line-height: 1.25;
  }
  .ph p,
  .lower :global(.mini p) {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .badge {
    background: var(--graphite);
    color: var(--on-graphite);
    font-size: var(--t-micro);
    font-weight: 600;
    line-height: 26px;
    padding: 0 12px;
    border-radius: 99px;
  }
  .gw {
    margin: auto auto 0;
    width: min(100%, max(232px, calc((100cqh - 150px) * 1.6)));
  }
  .ends {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    font-size: var(--t-micro);
    color: var(--ink-3);
    margin-top: 9px;
  }
  .ends b {
    color: var(--ink);
    font-weight: 540;
    font-size: var(--t-label);
  }
  .def {
    margin-top: auto;
    text-align: center;
    color: var(--ink-3);
    font-size: var(--t-micro);
    text-wrap: balance;
    line-height: 1.35;
  }
  .lower :global(.mini) {
    padding: 17px 18px;
    display: flex;
    flex-direction: column;
  }
  h3 {
    font-size: 0.9375rem;
    font-weight: 600;
    letter-spacing: -0.015em;
  }
  .mb {
    margin-top: auto;
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
  }
  .big {
    font-size: 2rem;
    font-weight: 600;
    letter-spacing: -0.04em;
    line-height: 0.95;
  }
  .mo {
    margin-top: auto;
    align-self: flex-end;
  }
  .nest {
    position: absolute;
    left: 4px;
    bottom: 3px;
  }
  .nest :global(.spend) {
    height: 100%;
    padding: 20px 20px;
  }
  .nest h2 {
    font-size: 1.3125rem;
  }
  .nest p {
    font-size: var(--t-label);
    color: var(--ink-3);
    line-height: 1.32;
    margin-top: 3px;
  }
  .nest p b {
    color: var(--ink);
    font-weight: 560;
  }
  .kn {
    position: absolute;
    right: 0;
    top: 0;
  }
  .chips {
    position: absolute;
    left: 12px;
    bottom: 12px;
    display: grid;
    grid-template-columns: repeat(4, auto);
    gap: 1px;
    padding: 5px;
    border-radius: 18px;
    background: color-mix(in srgb, var(--pearl) 60%, transparent);
  }
  .chips .clearpick {
    grid-column: 1 / -1;
    width: 100%;
    height: 24px;
    border-radius: 99px;
    background: var(--graphite);
    color: var(--on-graphite);
    font-size: var(--t-micro);
    font-weight: 600;
  }
  .chips .clearpick::before {
    content: none;
  }
  .chips button {
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    border-radius: 50%;
  }
  .chips button::before {
    content: '';
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--c);
    transition:
      transform var(--d-quick) var(--arrive),
      box-shadow var(--d-quick) ease;
  }
  .chips .on::before {
    transform: scale(1.2);
    box-shadow:
      0 0 0 2.5px var(--pearl),
      0 0 0 4px var(--c);
  }
  .swatches {
    position: absolute;
    right: 16px;
    bottom: 14px;
    width: 104px;
    height: 128px;
    pointer-events: none;
  }
  .sw {
    position: absolute;
    width: 80px;
    height: 100px;
    border-radius: 12px;
    color: #1b1b1c;
    padding: 8px 9px;
    font: 380 0.6875rem/1.15 var(--serif);
    box-shadow:
      0 8px 18px -8px rgba(30, 30, 44, 0.4),
      inset 0 0 0 1px rgba(255, 255, 255, 0.5);
    background:
      radial-gradient(circle at 130% 124%, transparent 50%, rgba(255, 255, 255, 0.55) 56%, transparent 63%),
      linear-gradient(150deg, color-mix(in oklab, var(--c) 24%, #fdfdfd), color-mix(in oklab, var(--c) 62%, #e9e9ea));
  }
  .sw b {
    position: absolute;
    left: 9px;
    bottom: 8px;
    font: 600 0.8125rem/1 var(--sans);
    letter-spacing: -0.03em;
  }
  .sw span {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sw.a {
    right: 18px;
    bottom: 0;
    transform: rotate(-7deg);
  }
  .sw.b {
    right: -4px;
    top: 0;
    transform: rotate(8deg);
    text-align: right;
  }
  .cbox {
    position: relative;
    min-height: 0;
  }
  .cbox :global(.chart) {
    height: 100%;
    padding: 18px 20px 16px;
    display: flex;
    flex-direction: column;
  }
  .ch {
    padding-left: 78px;
  }
  .ch h2 {
    font-size: var(--t-title);
    margin-bottom: 9px;
  }
  .plot {
    flex: 1;
    min-height: 0;
    margin-top: 20px;
  }
  .ck {
    position: absolute;
    left: 0;
    top: 0;
  }
  .aside :global(.split) {
    padding: 17px 24px 18px;
  }
  .sp {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr) auto;
    gap: 6px;
    align-items: center;
  }
  .sp span {
    display: block;
    font-size: var(--t-label);
    color: var(--ink-2);
  }
  .sp b {
    font-size: 1.5rem;
    font-weight: 600;
    letter-spacing: -0.034em;
    line-height: 1.15;
  }
  .sp div:nth-of-type(2) {
    padding-left: 14px;
  }
  .bar {
    display: flex;
    align-items: flex-end;
    margin-top: 13px;
    height: 30px;
    gap: 3px;
  }
  .bar i {
    height: 100%;
    background: repeating-linear-gradient(90deg, var(--bar) 0 1.4px, transparent 1.4px 4px);
  }
  .bar u {
    height: 15px;
    background: var(--graphite);
  }
  .next {
    background: var(--ring);
    border-radius: 44px;
    margin: 0 -7px -4px;
    padding: 14px 7px 7px;
  }
  .nh {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    padding: 0 24px 10px;
  }
  .nh button {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .nh h2 {
    font-size: 1.1875rem;
  }
  .rows {
    container-type: inline-size;
    display: grid;
    gap: 5px;
    grid-auto-rows: 78px;
  }
  .aside {
    grid-template-rows: minmax(0, 1.12fr) auto auto;
  }
  .tint {
    position: absolute;
    inset: 0;
    border-radius: 42px;
    opacity: 0;
    transition: opacity var(--d-camera) ease;
    background: radial-gradient(
      80% 80% at 92% 100%,
      color-mix(in oklab, var(--cat) 17%, transparent),
      transparent 100%
    );
    z-index: -1;
  }
  .tint.lit {
    opacity: 1;
  }
  /* A short window shrinks the two swatch cards before they can reach the sentence above them. */
  @media (max-height: 860px) {
    .swatches {
      transform: scale(0.76);
      transform-origin: 100% 100%;
    }
    .gw {
      width: min(100%, max(188px, calc((100cqh - 130px) * 1.6)));
    }
    .lower :global(.score) {
      padding: 15px 18px 12px;
    }
    .metrics {
      height: 100px;
    }
    .nest :global(.spend) {
      padding: 16px 18px;
    }
  }
  @container room (max-width:1090px) {
    .aside {
      grid-template: 'a b' auto 'a c' auto / 1fr 1fr;
      padding: 0 10px 14px;
    }
    .cbox {
      grid-area: a;
      min-height: 380px;
    }
    .aside :global(.split) {
      grid-area: b;
    }
    .next {
      grid-area: c;
    }
  }
  @container room (max-width:860px) {
    .metric :global(svg) {
      display: none;
    }
    .ctlbox {
      width: 226px;
    }
    .say {
      width: calc(100% - 300px);
    }
  }
  .metric small {
    justify-self: end;
    align-self: last baseline;
    white-space: nowrap;
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .metric :global(svg) {
    justify-self: end;
  }
  .clear {
    color: var(--ink-2);
    padding: 22px 24px;
  }
  .fail {
    position: absolute;
    left: 32px;
    top: 210px;
    color: var(--ink-2);
    max-width: 46ch;
  }
</style>
