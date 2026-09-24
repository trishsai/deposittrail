<script module lang="ts">
  import { specs } from '../../lib/stage/geometry.svelte';
  // The same shelf as the other sections. Set as this module loads, before the stage takes its shape.
  specs.settings = { shelf: 0.52, nestW: 0.29, nestH: 0.24 };
</script>

<script lang="ts">
  // The business's own records stand behind the shelf; one settings topic at a time sits on it;
  // the last backup is in the nest and the categories are beside.
  import type { Component } from 'svelte';
  import { fade } from 'svelte/transition';
  import { call, isTauri, revealFile } from '../../lib/api/client';
  import type { RowSet } from '../../lib/api/types';
  import { amountText, count, day, money, parseAmount, plural, stamp } from '../../lib/format';
  import { catColor } from '../../lib/design/category';
  import { edges } from '../../lib/design/edges';
  import { openDrill } from '../../lib/evidence/open';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { stage } from '../../lib/stage/geometry.svelte';
  import { goto } from '../../lib/stage/navigate.svelte';
  import { app, changed, openBusiness } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import { showTour, tour } from '../../lib/tour/state.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Icon from '../../lib/ui/Icon.svelte';
  import Orb from '../../lib/ui/Orb.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';
  import { HORIZON } from '../cash/scenario.svelte';
  import ThemeScenes from './ThemeScenes.svelte';
  import { actionWords, gigabytes } from './words';

  const business = $derived(app.business!);
  const zones = Intl.supportedValuesOf('timeZone');
  const bid = () => ({ business_id: business.id });
  const settings = query('settings_get', bid);
  const detail = query('business_get', bid);
  const imports = query('import_list', bid);
  const categories = query('categories_list', bid);
  const spending = query('spending_get', () => ({ business_id: business.id, period: { kind: 'month' } }));
  const log = query('audit_list', () => ({ business_id: business.id, page: { limit: 200 } }));
  const outlook = query('cash_outlook', () => ({ business_id: business.id, horizon_days: HORIZON }));
  const info = query('app_info', () => ({}));
  const size = query('data_size', () => ({}));
  const agent = query('agent_status', () => ({}));

  let topic = $state('business');
  let name = $state(''),
    zone = $state(''),
    cushion = $state(''),
    saving = $state('');
  $effect(() => {
    name = business.name;
    zone = business.timezone;
  });
  const kept = $derived(settings.data?.values['cash.buffer_minor']);
  $effect(() => {
    cushion = typeof kept === 'number' && kept ? amountText(kept, business.currency) : '';
  });
  const wanted = $derived(cushion.trim() ? parseAmount(cushion, business.currency) : 0);
  const moved = $derived(!!settings.data && wanted !== null && wanted !== (typeof kept === 'number' ? kept : 0));
  const edited = $derived(!!name.trim() && (name.trim() !== business.name || zone !== business.timezone));
  const aiOff = $derived(settings.data?.values['ai.enabled'] === false);

  const n = (label: string) => detail.data?.counts.find((c) => c.label === label)?.count ?? 0;
  const documents = $derived(imports.data?.filter((b) => b.source_kind.startsWith('pdf_')).length ?? 0);
  const rows = (el: HTMLElement, set: RowSet, title: string) =>
    openDrill(el, { op: 'rows_query', args: { business_id: business.id, query: set } }, title);
  const ledger = (el: HTMLElement) => sheet(el, () => import('../../lib/files/LedgerSheet.svelte'), 'All transactions');
  const records = $derived([
    { label: 'Bank', count: n('Bank transactions'), mat: 'm-row-mist', open: ledger },
    {
      label: 'Sales',
      count: n('Sales'),
      mat: 'm-champagne',
      open: (el: HTMLElement) => rows(el, { set: 'sales', period: { kind: 'all' } }, 'Sales'),
    },
    { label: 'Payouts', count: n('Payouts'), mat: 'm-iris', open: () => goto('in') },
    {
      label: 'Bills',
      count: n('Vendor bills'),
      mat: 'm-tide',
      open: (el: HTMLElement) => rows(el, { set: 'vendor_bills', vendor_id: null, open_only: false }, 'Vendor bills'),
    },
    { label: 'Invoices', count: n('Customer invoices'), mat: 'm-pearl', open: () => goto('recv') },
    { label: 'Documents', count: documents, mat: 'm-row-gold', open: () => goto('records') },
  ]);
  const backup = $derived(log.data?.rows.find((r) => r.action === 'backup.create') ?? null);
  const sizes = $derived(
    size.data
      ? `Records ${gigabytes(size.data.database_bytes)}, ${plural(size.data.files_count, 'stored file')} ${gigabytes(size.data.files_bytes)}, ${plural(size.data.backups_count, 'backup')} ${gigabytes(size.data.backups_bytes)}`
      : '',
  );
  const finder = $derived(info.data?.platform === 'windows' ? 'Show in File Explorer' : 'Show in Finder');
  const spent = $derived(spending.data?.state === 'ok' ? spending.data.data.categories : []);
  const unspent = $derived(
    spending.data
      ? (categories.data ?? []).filter((c) => c.kind === 'expense' && !spent.some((s) => s.category.ref.id === c.id))
      : [],
  );
  const ahead = $derived(outlook.data?.state === 'ok' ? outlook.data.data : null);
  const lows = $derived(
    ahead
      ? [
          { label: 'Lowest balance expected', at: ahead.lowest_expected.date, amount: ahead.lowest_expected.expected },
          { label: 'If estimated money does not arrive', at: ahead.lowest_low.date, amount: ahead.lowest_low.low },
        ]
      : [],
  );

  async function saveBusiness(e: SubmitEvent) {
    e.preventDefault();
    if (!edited) return;
    saving = 'business';
    try {
      await call('business_update', { business_id: business.id, name: name.trim(), timezone: zone });
      await openBusiness(business.id);
      say('Business details saved.');
    } catch (err) {
      problem(err);
    }
    saving = '';
  }
  async function saveCushion(e: SubmitEvent) {
    e.preventDefault();
    if (!moved || wanted === null) return;
    saving = 'cushion';
    try {
      await call('settings_set', { business_id: business.id, key: 'cash.buffer_minor', value: wanted || null });
      changed();
      say(
        wanted ? `Cash cushion set to ${money({ minor: wanted, currency: business.currency })}.` : 'No cushion kept.',
      );
    } catch (err) {
      problem(err);
    }
    saving = '';
  }
  async function sheet(el: HTMLElement, load: () => Promise<{ default: Component<any> }>, label: string) {
    const from = el.closest<HTMLElement>('.panel') ?? el;
    try {
      openLayer(from, (await load()).default, {}, label);
    } catch (err) {
      problem(err);
    }
  }
  const open = (e: Event, load: () => Promise<{ default: Component<any> }>, label: string) =>
    sheet(e.currentTarget as HTMLElement, load, label);
  const backupSheet = (e: Event) => open(e, () => import('./BackupSheet.svelte'), 'Backup and restore');
</script>

<div class="content" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
  <div class="say">
    <h1>Everything is on this computer</h1>
    <p>
      {business.name}.
      {#if detail.data}{plural(n('Bank transactions'), 'bank transaction')} and {plural(n('Sales'), 'sale')} from {plural(
          n('Imported files'),
          'file',
        )}.{/if}<br />
      {!log.data ? '' : backup ? `Last backup ${stamp(backup.at)}.` : 'No backup has been made yet.'}
      {#if size.data}<span title={sizes}>{gigabytes(size.data.total_bytes)} on disk.</span>{/if}
    </p>
  </div>

  <Panel class="ctl" r={26} fill="var(--glass)" edge="var(--glass-edge)">
    <b>Keep it safe</b>
    <Button size="s" tone="dark" onclick={backupSheet}>Back up now</Button>
    <Button size="s" onclick={backupSheet}>Restore</Button>
    {#if isTauri}<Button size="s" tone="quiet" onclick={() => info.data && revealFile(info.data.data_dir)}>
        {finder}
      </Button>{/if}
    <p class="path" title={info.data?.data_dir}><bdi>{info.data?.data_dir ?? ''}</bdi></p>
  </Panel>

  <ul class="shelved" style:height="{Math.max(64, Math.min(170, stage.shelfY - 244))}px" style:top="{stage.shelfY}px">
    {#each records as r, i (r.label)}
      <li style:--step={[0.82, 0.92, 1, 0.94, 0.86, 0.76][i]}>
        <button class="rec stand" onclick={(e) => r.open(e.currentTarget)}>
          <span class="mat {r.mat}"></span>
          <span>{r.label}</span>
          <b class="num">{detail.data ? count(r.count) : ''}</b>
        </button>
      </li>
    {/each}
  </ul>

  <div class="topics" style:top="{stage.shelfY + 14}px">
    <Segmented
      label="Settings topic"
      options={[
        { id: 'business', label: 'Business' },
        { id: 'cushion', label: 'Cash cushion' },
        { id: 'look', label: 'Appearance' },
        { id: 'ai', label: 'Local AI' },
        { id: 'activity', label: 'Activity' },
      ]}
      bind:value={topic}
    />
  </div>

  <div class="surface" style:left="{stage.nestW + 18}px" style:top="{stage.shelfY + 70}px">
    <Panel class="topic" r={32}>
      {#if topic === 'business'}
        <form class="fields two" onsubmit={saveBusiness}>
          <h2>Business</h2>
          <label>Name<input bind:value={name} maxlength="80" autocomplete="off" required /></label>
          <label>
            Time zone
            <select bind:value={zone}>
              {#each zones.includes(zone) || !zone ? zones : [zone, ...zones] as z (z)}
                <option value={z}>{z.replaceAll('_', ' ')}</option>
              {/each}
            </select>
          </label>
          <div class="actions">
            <Button type="submit" size="s" tone="dark" busy={saving === 'business'} disabled={!edited}>Save</Button>
            <span class="hint">Amounts are in {business.currency}.</span>
          </div>
        </form>
      {:else if topic === 'cushion'}
        <form class="fields" onsubmit={saveCushion}>
          <h2>Cash cushion</h2>
          <label>
            Keep at least, in {business.currency}
            <input bind:value={cushion} inputmode="decimal" placeholder="0" autocomplete="off" />
            <span class="hint">
              {wanted === null
                ? 'Type an amount such as 5,000.'
                : 'The forecast warns when cash would drop below this.'}
            </span>
          </label>
          <div class="actions">
            <Button type="submit" size="s" tone="dark" busy={saving === 'cushion'} disabled={!moved}>
              Save cushion
            </Button>
          </div>
          <dl>
            {#each lows as l (l.label)}
              <div>
                <dt>{l.label}<small>{day(l.at, business.as_of_date ?? undefined)}</small></dt>
                <dd class={['num', l.amount.minor < 0 && 'neg']}>{money(l.amount)}</dd>
              </div>
            {/each}
          </dl>
        </form>
      {:else if topic === 'look'}
        <h2>Appearance</h2>
        <ThemeScenes />
      {:else if topic === 'ai'}
        <h2>Local AI</h2>
        <p>
          {aiOff
            ? 'Turned off.'
            : !agent.data
              ? 'Looking for a local model.'
              : !agent.data.installed
                ? 'Not installed. Everything works without it.'
                : agent.data.models.length
                  ? `Ready with ${agent.data.selected_model ?? agent.data.models[0]!.name}.`
                  : 'Installed, with no model yet.'}
        </p>
        <ul class="facts">
          <li>
            <Icon name="search" size={16} />Answers questions about a payout, bill or payment, and lists each record it
            read.
          </li>
          <li><Icon name="dispute" size={16} />Runs on this computer through Ollama. Nothing is sent anywhere.</li>
          <li><Icon name="check" size={16} />Never changes a record. You accept or reject what it finds.</li>
        </ul>
        <Button size="s" onclick={(e: Event) => open(e, () => import('./AiSheet.svelte'), 'Local AI')}>Set up</Button>
      {:else}
        <h2>Latest changes</h2>
        <ul class="log">
          {#each log.data?.rows.slice(0, 4) ?? [] as r (r.id)}
            <li><span>{actionWords(r.action)}</span><small class="num">{day(r.at)}</small></li>
          {:else}<li>{log.data ? 'Nothing has been changed yet.' : ''}</li>{/each}
        </ul>
        <Button size="s" onclick={(e: Event) => open(e, () => import('./ActivitySheet.svelte'), 'Activity log')}>
          Open the activity log
        </Button>
      {/if}
    </Panel>
  </div>

  <div class="nest" style:width="{stage.nestW - 14}px" style:height="{stage.nestH - 14}px">
    <Panel class="last" shape="knob-tr" r={34} ring={9} fill="var(--well)" edge="none">
      <h2>Last backup</h2>
      <p>{!log.data ? '' : backup ? stamp(backup.at) : 'None yet. A backup holds every business.'}</p>
    </Panel>
    <div class="kn">
      <Orb size={50} tone="dark" label="Back up now" onclick={backupSheet} />
    </div>
  </div>
</div>

<div class="aside" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
  <Panel class="side cats" r={36} ring={7} fill="var(--well)" edge="none">
    <h2>Categories</h2>
    <p>Spent this month.</p>
    <ul {@attach edges}>
      {#each spent as s (s.category.ref.id)}
        <li>
          <i style:background={catColor(s.category)}></i>
          <span title={s.category.name}>{s.category.name}</span>
          <b class="num">{money(s.amount)}</b>
        </li>
      {/each}
      {#each unspent as c (c.id)}
        <li class="none">
          <i style:background={catColor(c)}></i><span title={c.name}>{c.name}</span><small>None</small>
        </li>
      {/each}
    </ul>
    <Button size="s" onclick={(e: Event) => open(e, () => import('./CategoriesSheet.svelte'), 'Categories')}>
      {categories.data ? `Edit all ${categories.data.length}` : 'Edit categories'}
    </Button>
  </Panel>
  <Panel class="side" r={36} ring={7} fill="var(--well-2)" edge="none">
    <h2>This business</h2>
    <p>Take it out as a file, or remove it.</p>
    <Button size="s" onclick={(e: Event) => open(e, () => import('./BusinessDataSheet.svelte'), 'Export or delete')}>
      Export or delete
    </Button>
  </Panel>
  <Panel class="side" r={36} ring={7} fill="var(--well-2)" edge="none">
    {#if business.is_sample}
      <h2>Sample tour</h2>
      <p>The planted problems, {tour.hidden ? 'one at a time' : 'in Tour at the top'}.</p>
    {:else}
      <h2>About</h2>
      <p>What this app is made of.</p>
    {/if}
    <div class="row">
      {#if business.is_sample && tour.hidden}<Button
          size="s"
          onclick={() => {
            showTour(true);
            say('The tour is back in the top corner.');
          }}
        >
          Reopen the tour
        </Button>{/if}
      <Button
        size="s"
        tone={business.is_sample && tour.hidden ? 'quiet' : 'pearl'}
        onclick={(e: Event) => open(e, () => import('./AboutSheet.svelte'), 'About')}
      >
        About
      </Button>
    </div>
  </Panel>
</div>

<style>
  .say {
    position: absolute;
    left: var(--st-x);
    top: var(--st-say);
    width: min(calc(100% - 340px), 440px);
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
    text-wrap: balance;
    margin-top: 12px;
    color: var(--ink-2);
    font-size: var(--t-lead);
    line-height: 1.4;
  }
  .content :global(.ctl) {
    position: absolute;
    right: var(--st-edge);
    top: var(--st-say);
    width: 230px;
    padding: 16px 18px;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
  }
  .content :global(.ctl .btn) {
    box-shadow: none;
  }
  .content :global(.ctl b) {
    font-size: var(--t-lead);
    font-weight: 600;
    letter-spacing: -0.02em;
  }
  /* The end of the folder path is the part that says where it is. */
  .path {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    direction: rtl;
    text-align: left;
    color: var(--ink-3);
    font-size: var(--t-micro);
    user-select: text;
    -webkit-user-select: text;
  }
  .shelved {
    position: absolute;
    left: 24px;
    right: 24px;
    translate: 0 -100%;
    display: grid;
    grid-template-columns: repeat(6, minmax(0, 1fr));
    align-items: end;
    gap: 8px;
  }
  .shelved li {
    height: calc(var(--step) * 100%);
    min-height: 60px;
  }
  .rec {
    position: relative;
    isolation: isolate;
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: space-between;
    padding: 12px 12px 10px;
    border-radius: 20px 20px 6px 6px;
    color: var(--on-mat);
    text-align: left;
    transition: transform var(--d-quick) var(--arrive);
  }
  @media (hover: hover) and (pointer: fine) {
    .rec:hover {
      transform: translateY(-5px);
    }
  }
  .mat {
    position: absolute;
    inset: 0;
    z-index: -1;
    border-radius: inherit;
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.9);
  }
  .rec span:not(.mat) {
    font: 360 var(--t-lead)/1.2 var(--serif);
  }
  .rec b {
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.03em;
  }
  .topics {
    position: absolute;
    left: 24px;
    right: 24px;
    display: flex;
  }
  .topics :global(.seg) {
    flex-wrap: wrap;
  }
  .surface {
    position: absolute;
    right: 18px;
    bottom: 16px;
  }
  .surface :global(.topic) {
    height: 100%;
    overflow: auto;
    padding: 18px 24px;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
  }
  .two {
    width: 100%;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    align-content: start;
  }
  .two h2,
  .two .actions {
    grid-column: 1 / -1;
  }
  .fields {
    width: 100%;
    max-width: 560px;
  }
  h2 {
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.025em;
    line-height: 1.25;
  }
  p {
    color: var(--ink-2);
    font-size: var(--t-label);
    line-height: 1.4;
  }
  .say p {
    font-size: var(--t-lead);
  }
  .facts {
    display: grid;
    gap: 9px;
    max-width: 520px;
    margin: 2px 0 6px;
    font-size: var(--t-label);
    line-height: 1.4;
  }
  .facts li {
    display: grid;
    grid-template-columns: 16px minmax(0, 1fr);
    gap: 10px;
  }
  .facts :global(svg) {
    margin-top: 1px;
    color: var(--ink-3);
  }
  dl {
    margin: 8px 0 0;
  }
  dl div {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    padding: 9px 0;
    box-shadow: inset 0 1px 0 var(--line);
    font-size: var(--t-label);
  }
  dt small {
    display: block;
  }
  dd {
    margin: 0;
    font-weight: 600;
    font-size: var(--t-body);
  }
  .neg {
    color: var(--st-late);
  }
  .log {
    width: 100%;
    max-width: 480px;
  }
  .log li {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    padding: 6px 0;
    font-size: var(--t-label);
  }
  .log li + li {
    box-shadow: inset 0 1px 0 var(--line);
  }
  small {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .nest :global(.last) {
    height: 100%;
    padding: 18px 20px;
  }
  .nest p {
    margin-top: 6px;
    max-width: calc(100% - 46px);
  }
  .aside {
    grid-template-rows: minmax(0, 1fr) auto auto;
  }
  .aside :global(.side) {
    padding: 18px 24px;
    display: grid;
    justify-items: start;
    align-content: start;
    gap: 8px;
    min-height: 0;
  }
  .aside :global(.cats) {
    grid-template-rows: auto auto minmax(0, 1fr) auto;
  }
  .aside ul {
    width: 100%;
    max-height: 100%;
    overflow: auto;
  }
  .none {
    color: var(--ink-3);
  }
  .aside li {
    display: grid;
    grid-template-columns: 10px minmax(0, 1fr) auto;
    align-items: center;
    gap: 10px;
    padding: 7px 0;
    font-size: var(--t-label);
  }
  .aside li + li {
    box-shadow: inset 0 1px 0 var(--line);
  }
  .aside li span {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .aside li b {
    font-weight: 600;
  }
  i {
    width: 10px;
    height: 10px;
    border-radius: 50%;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  /* Short windows: smaller statement and tighter side cards. */
  @media (max-height: 760px) {
    h1 {
      font-size: var(--t-big);
    }
    .say {
      top: 74px;
    }
    .aside :global(.side) {
      padding: 12px 18px;
      gap: 4px;
    }
    .surface :global(.topic) {
      padding: 12px 18px;
      gap: 6px;
    }
  }
  /* Below the stage the side cards sit in two columns at their natural height. */
  @container room (max-width: 1090px) {
    .aside {
      align-items: start;
      grid-template-columns: 1fr 1fr;
      grid-template-rows: auto auto;
      padding: 0 10px 14px;
    }
    .aside :global(.side) {
      min-height: auto;
    }
    .aside :global(.cats) {
      grid-row: span 2;
      overflow: visible;
    }
  }
  @container room (max-width: 860px) {
    h1 {
      font-size: var(--t-big);
    }
    .content :global(.ctl) {
      width: 200px;
    }
    .say {
      width: calc(100% - 270px);
    }
  }
</style>
