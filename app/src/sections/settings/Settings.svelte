<script lang="ts">
  // Business, money cushion and appearance on the shelf; data actions below; categories and AI beside.
  import type { Component } from 'svelte';
  import { fade } from 'svelte/transition';
  import { call, isTauri, revealFile } from '../../lib/api/client';
  import { money, parseAmount, amountText } from '../../lib/format';
  import { catColor } from '../../lib/design/category';
  import { applyTheme, theme, type Theme } from '../../lib/design/theme.svelte';
  import { openLayer } from '../../lib/stage/layers.svelte';
  import { stage } from '../../lib/stage/geometry.svelte';
  import { app, changed, openBusiness } from '../../lib/state/app.svelte';
  import { query } from '../../lib/state/query.svelte';
  import { problem, say } from '../../lib/state/toast.svelte';
  import { showTour, tour } from '../../lib/tour/state.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Panel from '../../lib/ui/Panel.svelte';
  import Segmented from '../../lib/ui/Segmented.svelte';

  const business = $derived(app.business!);
  const zones = Intl.supportedValuesOf('timeZone');
  const bid = () => ({ business_id: business.id });
  const settings = query('settings_get', bid);
  const categories = query('categories_list', bid);
  const info = query('app_info', () => ({}));
  const agent = query('agent_status', () => ({}));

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
  async function sheet(e: Event, load: () => Promise<{ default: Component<any> }>, label: string) {
    const from = (e.currentTarget as HTMLElement).closest<HTMLElement>('.panel');
    try {
      openLayer(from, (await load()).default, {}, label);
    } catch (err) {
      problem(err);
    }
  }
</script>

<div class="content" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
  <h1 class="statement">Settings</h1>
  <p class="sub">Everything here stays on this computer.</p>

  <div class="upper" style:top="{stage.shelfY + 18}px" style:bottom="{stage.nestH + 14}px">
    <Panel class="tile" r={30}>
      <form class="fields" onsubmit={saveBusiness}>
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
    </Panel>
    <Panel class="tile" r={30}>
      <form class="fields" onsubmit={saveCushion}>
        <h2>Cash cushion</h2>
        <label>
          Keep at least, in {business.currency}
          <input bind:value={cushion} inputmode="decimal" placeholder="0" autocomplete="off" />
          <span class="hint">
            {wanted === null ? 'Type an amount such as 5,000.' : 'The forecast warns when cash would drop below this.'}
          </span>
        </label>
        <div class="actions">
          <Button type="submit" size="s" busy={saving === 'cushion'} disabled={!moved}>Save cushion</Button>
        </div>
      </form>
      <div class="look">
        <h2>Appearance</h2>
        <Segmented
          label="Theme"
          size="s"
          value={theme.choice}
          options={[
            { id: 'system', label: 'System' },
            { id: 'light', label: 'Light' },
            { id: 'dark', label: 'Dark' },
          ]}
          onchange={(v) => applyTheme(v as Theme)}
        />
      </div>
    </Panel>
  </div>

  <div class="where" style:width="{stage.nestW - 18}px" style:height="{stage.nestH - 8}px">
    <Panel class="tile" r={28}>
      <h2>Your data</h2>
      <p class="path" title={info.data?.data_dir}><bdi>{info.data?.data_dir ?? ''}</bdi></p>
      {#if isTauri}
        <Button size="s" onclick={() => info.data && revealFile(info.data.data_dir)}>Show folder</Button>
      {/if}
    </Panel>
  </div>

  <div class="lower" style:left="{stage.nestW + 20}px" style:height="{stage.nestH - 8}px">
    <Panel class="tile" r={28}>
      <h2>Keep it safe</h2>
      <p>Backup, or take this business out.</p>
      <div class="actions">
        <Button size="s" onclick={(e: Event) => sheet(e, () => import('./BackupSheet.svelte'), 'Backup and restore')}>
          Backup
        </Button>
        <Button
          size="s"
          tone="quiet"
          onclick={(e: Event) => sheet(e, () => import('./BusinessDataSheet.svelte'), 'Export or delete')}
        >
          Export or delete
        </Button>
      </div>
    </Panel>
    <Panel class="tile" r={28}>
      <h2>Record</h2>
      <p>What changed, and what this app is made of.</p>
      <div class="actions">
        <Button size="s" onclick={(e: Event) => sheet(e, () => import('./ActivitySheet.svelte'), 'Activity log')}>
          Activity log
        </Button>
        <Button size="s" tone="quiet" onclick={(e: Event) => sheet(e, () => import('./AboutSheet.svelte'), 'About')}>
          About
        </Button>
      </div>
    </Panel>
  </div>
</div>

<div class="aside" in:fade={{ duration: 260 }} out:fade={{ duration: 110 }}>
  <div class="stack">
    <Panel class="tile" r={34}>
      <h2>Categories</h2>
      <ul>
        {#each categories.data?.slice(0, 8) ?? [] as c (c.id)}
          <li><i style:background={catColor(c)}></i><span title={c.name}>{c.name}</span></li>
        {/each}
      </ul>
      <Button size="s" onclick={(e: Event) => sheet(e, () => import('./CategoriesSheet.svelte'), 'Categories')}>
        {categories.data && categories.data.length > 8 ? `Edit all ${categories.data.length}` : 'Edit categories'}
      </Button>
    </Panel>
    <Panel class="tile" r={34}>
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
      <Button size="s" onclick={(e: Event) => sheet(e, () => import('./AiSheet.svelte'), 'Local AI')}>Set up</Button>
    </Panel>
    {#if business.is_sample}
      <Panel class="tile" r={34}>
        <h2>Sample tour</h2>
        <p>The planted problems, one at a time.</p>
        <Button
          size="s"
          disabled={!tour.hidden}
          onclick={() => {
            showTour(true);
            say('The tour is back in the top corner.');
          }}
        >
          {tour.hidden ? 'Reopen the tour' : 'The tour is open'}
        </Button>
      </Panel>
    {/if}
  </div>
</div>

<style>
  .sub {
    position: absolute;
    left: 32px;
    top: 140px;
    color: var(--ink-2);
  }
  h2 {
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.025em;
  }
  .upper {
    position: absolute;
    left: 24px;
    right: 24px;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    grid-auto-rows: 100%;
    gap: 14px;
  }
  .upper :global(.tile) {
    padding: 20px 22px;
    overflow: auto;
  }
  .look {
    margin-top: 18px;
    display: grid;
    gap: 8px;
    justify-items: start;
  }
  .look h2 {
    font-size: var(--t-body);
  }
  .where {
    position: absolute;
    left: 10px;
    bottom: 10px;
  }
  .lower {
    position: absolute;
    right: 24px;
    bottom: 14px;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 14px;
  }
  .where :global(.tile),
  .lower :global(.tile) {
    height: 100%;
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    overflow: hidden;
  }
  .where h2,
  .lower h2 {
    font-size: var(--t-body);
  }
  .where p,
  .lower p {
    color: var(--ink-2);
    font-size: var(--t-label);
    line-height: 1.35;
  }
  .where .path {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow: hidden;
    overflow-wrap: anywhere;
    flex: none;
    user-select: text;
    -webkit-user-select: text;
  }
  .where :global(.btn),
  .lower .actions {
    margin-top: auto;
    align-self: start;
  }
  .lower .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .stack {
    display: grid;
    align-content: start;
    gap: 14px;
    min-height: 0;
    overflow: auto;
    scrollbar-width: none;
  }
  .stack :global(.tile) {
    padding: 22px 24px;
    display: grid;
    justify-items: start;
    gap: 10px;
  }
  .stack p {
    color: var(--ink-2);
    font-size: var(--t-label);
  }
  ul {
    width: 100%;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px 14px;
    font-size: var(--t-label);
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  li span {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  i {
    width: 10px;
    height: 10px;
    flex: none;
    border-radius: 50%;
  }
  /* Short windows: tighter tiles, so both forms show whole. */
  @media (max-height: 860px) {
    .upper :global(.tile) {
      padding: 14px 18px;
    }
    .upper .fields {
      gap: 7px;
    }
    .upper .fields label {
      gap: 3px;
    }
    .upper .fields input,
    .upper .fields select {
      height: 34px;
    }
    .upper h2 {
      font-size: var(--t-body);
    }
    .look {
      margin-top: 8px;
      gap: 5px;
    }
  }
  /* As a second scene below the stage it takes its natural height; the page scrolls. */
  @container room (max-width:1090px) {
    .stack {
      min-height: auto;
      overflow: visible;
    }
  }
</style>
