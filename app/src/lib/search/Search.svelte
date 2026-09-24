<script lang="ts">
  // The dark pill widens into the field and its results open beneath it as one surface.
  import { tick } from 'svelte';
  import { call } from '../api/client';
  import type { RecordRef, RefKind, SearchResults } from '../api/types';
  import { reduced, ease } from '../design/motion';
  import { openDrill, openRef } from '../evidence/open';
  import { day, money } from '../format';
  import { layers } from '../stage/layers.svelte';
  import { goto } from '../stage/navigate.svelte';
  import { sections } from '../stage/sections';
  import { app } from '../state/app.svelte';
  import Icon from '../ui/Icon.svelte';
  import { openBrief } from '../brief/open';
  import { openAsk } from '../investigate/open';
  import { asking, typedDate } from './query';
  import { edges } from '../design/edges';

  interface Item {
    key: string;
    title: string;
    sub: string;
    icon: string;
    amount?: string;
    date?: string;
    run: (el: HTMLElement) => void;
  }
  const RECENT = 'dt-recent-searches';

  let open = $state(false),
    text = $state(''),
    at = $state(0),
    results = $state.raw<SearchResults | null>(null),
    onDay = $state.raw<Item[]>([]),
    recent = $state<string[]>(JSON.parse(localStorage.getItem(RECENT) ?? '[]')),
    pending = $state(false);
  let input: HTMLInputElement | undefined = $state(),
    surface: HTMLElement | undefined = $state(),
    pill: HTMLButtonElement | undefined = $state();
  let turn = 0;

  const names: Partial<Record<RefKind, string>> = {
    bank_transaction: 'Bank records',
    invoice: 'Your invoices',
    vendor_bill: 'Supplier bills',
    vendor: 'Suppliers',
    customer: 'Customers',
    source_file: 'Imported files',
  };
  const icons: Partial<Record<RefKind, string>> = {
    bank_transaction: 'bank',
    invoice: 'invoice',
    vendor_bill: 'invoice',
    vendor: 'sale',
    customer: 'sale',
    source_file: 'records',
  };

  async function show(animate: boolean) {
    if (open) return;
    open = true;
    at = 0;
    await tick();
    input?.focus();
    input?.select();
    if (animate && !reduced() && surface && pill) {
      const to = surface.getBoundingClientRect(),
        from = pill.getBoundingClientRect();
      const side = Math.max(0, (to.width - from.width) / 2);
      surface.animate(
        [
          { clipPath: `inset(0 ${side}px ${Math.max(0, to.height - from.height)}px ${side}px round 30px)` },
          { clipPath: 'inset(0 0 0 0 round 30px)' },
        ],
        { duration: 340, easing: ease.drawer },
      );
    }
  }
  function hide() {
    if (!open) return;
    open = false;
    text = '';
    results = null;
    onDay = [];
    void tick().then(() => pill?.focus({ preventScroll: true }));
  }
  function remember() {
    const q = text.trim();
    if (!q) return;
    recent = [q, ...recent.filter((r) => r !== q)].slice(0, 4);
    localStorage.setItem(RECENT, JSON.stringify(recent));
  }

  const record = (ref: RecordRef, title: string) => (el: HTMLElement) => {
    remember();
    void openRef(el, ref, title);
  };
  const leave = (then: () => void) => () => {
    hide();
    then();
  };

  const actions = $derived.by((): Item[] => [
    {
      key: 'import',
      title: 'Import records',
      sub: 'Add a bank, processor or bill file',
      icon: 'plus',
      run: leave(() => void goto('records')),
    },
    {
      key: 'brief',
      title: 'Morning brief',
      sub: 'Today in a few sentences',
      icon: 'spark',
      run: (el) => openBrief(el),
    },
    {
      key: 'ask',
      title: 'Ask a question',
      sub: 'Answered from your records, on this computer',
      icon: 'search',
      run: (el) => void openAsk(el),
    },
    {
      key: 'pay',
      title: 'Can we pay this?',
      sub: 'Check a payment against the cash calendar',
      icon: 'calendar',
      run: leave(() => void goto('cash', { ask: true })),
    },
    ...sections.map((s) => ({
      key: 'go-' + s.id,
      title: s.label,
      sub: 'Go to this section',
      icon: s.icon,
      run: leave(() => void goto(s.id)),
    })),
  ]);

  const groups = $derived.by(() => {
    const q = text.trim().toLowerCase();
    const out: { name: string; items: Item[] }[] = [];
    if (!q) {
      if (recent.length)
        out.push({
          name: 'Recent searches',
          items: recent.map((r) => ({
            key: 'r-' + r,
            title: r,
            sub: 'Search again',
            icon: 'clock',
            run: () => {
              text = r;
              input?.focus();
              void look();
            },
          })),
        });
      out.push({ name: 'Quick actions', items: actions.slice(0, 4) });
      out.push({ name: 'Go to', items: actions.slice(4) });
      return out;
    }
    const kind = asking(q),
      question = text.trim();
    const ask = {
      name: 'Ask',
      items: [
        {
          key: 'ask-this',
          title: question,
          sub: 'Answered from your records, on this computer',
          icon: 'spark',
          run: (el: HTMLElement) => {
            remember();
            void openAsk(el, question);
          },
        },
      ],
    };
    if (kind === 'question') out.push(ask);
    const matched = actions.filter((a) => a.title.toLowerCase().includes(q)).slice(0, 4);
    if (matched.length) out.push({ name: 'Actions', items: matched });
    if (onDay.length) out.push({ name: 'Bank records on that day', items: onDay });
    for (const g of results?.groups ?? [])
      out.push({
        name: names[g.kind] ?? 'Records',
        items: g.hits.map((h) => ({
          key: h.ref.kind + h.ref.id,
          title: h.title,
          sub: h.subtitle,
          icon: icons[h.ref.kind] ?? 'records',
          amount: h.amount ? money(h.amount) : undefined,
          date: h.date ? day(h.date, app.business?.as_of_date ?? undefined) : undefined,
          run: record(h.ref, h.title),
        })),
      });
    if (kind === 'maybe') out.push(ask);
    return out;
  });
  const flat = $derived(groups.flatMap((g) => g.items));

  async function look() {
    const q = text.trim(),
      business_id = app.business?.id,
      mine = ++turn;
    at = 0;
    if (!q || !business_id) {
      results = null;
      onDay = [];
      return;
    }
    pending = true;
    const asOf = app.business?.as_of_date ?? new Date().toISOString().slice(0, 10);
    const date = typedDate(q, asOf);
    try {
      const [found, rows] = await Promise.all([
        call('search', { business_id, query: q, limit: 5 }),
        date
          ? call('transactions_list', {
              business_id,
              filter: { date_from: date, date_to: date },
              page: { limit: 8 },
            })
          : null,
      ]);
      if (mine !== turn) return;
      results = found;
      onDay = (rows?.rows ?? []).map((r) => ({
        key: 'd-' + r.ref.kind + r.ref.id,
        title: r.description,
        sub: r.state_label ?? 'Bank record',
        icon: 'bank',
        amount: money(r.amount),
        date: r.date ? day(r.date, asOf) : undefined,
        run: record(r.ref, r.description),
      }));
    } catch {
      if (mine === turn) results = null;
    } finally {
      if (mine === turn) pending = false;
    }
  }

  function move(to: number) {
    at = (to + flat.length) % Math.max(1, flat.length);
    void tick().then(() => document.getElementById(`sr-${at}`)?.scrollIntoView({ block: 'nearest' }));
  }
  function key(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      move(at + (e.key === 'ArrowDown' ? 1 : -1));
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const el = document.getElementById(`sr-${at}`);
      if (el) flat[at]?.run(el);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      hide();
    }
  }
  function shortcut(e: KeyboardEvent) {
    if (e.key.toLowerCase() !== 'k' || !(e.metaKey || e.ctrlKey) || layers.list.length) return;
    e.preventDefault();
    if (open) hide();
    else void show(false);
  }
  const offsets = $derived(groups.map((g, i) => groups.slice(0, i).reduce((n, x) => n + x.items.length, 0)));
</script>

<svelte:window onkeydown={shortcut} />

<button
  bind:this={pill}
  class={['pill key dark', open && 'gone']}
  onclick={(e) => show(e.detail > 0)}
  aria-label="Search everything"
  aria-keyshortcuts="Meta+K Control+K"
  aria-expanded={open}
>
  <span><Icon name="search" size={16} w={2} /></span>Search records
</button>

{#if open}
  <button class="veil" tabindex="-1" aria-label="Close search" onclick={hide}></button>
  <div class="surface" bind:this={surface}>
    <label class="bar">
      <span><Icon name="search" size={16} w={2} /></span>
      <input
        bind:this={input}
        bind:value={text}
        oninput={look}
        onkeydown={key}
        placeholder="A name, an amount, a date or a question"
        role="combobox"
        aria-label="Search everything"
        aria-expanded="true"
        aria-controls="search-list"
        aria-activedescendant={flat.length ? `sr-${at}` : undefined}
        aria-autocomplete="list"
        autocomplete="off"
        spellcheck="false"
      />
      <kbd>esc</kbd>
    </label>
    <div class="list" {@attach edges} id="search-list" role="listbox" aria-label="Results">
      {#each groups as g, gi (g.name)}
        <div role="group" aria-label={g.name}>
          <h3>{g.name}</h3>
          {#each g.items as it, i (it.key)}
            {const n = $derived((offsets[gi] ?? 0) + i)}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <div
              id="sr-{n}"
              class={['row', n === at && 'on']}
              role="option"
              tabindex="-1"
              aria-selected={n === at}
              onpointermove={() => (at = n)}
              onpointerdown={(e) => e.preventDefault()}
              onclick={(e) => it.run(e.currentTarget)}
            >
              <span class="ic"><Icon name={it.icon} size={17} w={1.8} /></span>
              <span class="t"><b>{it.title}</b><small>{it.sub}</small></span>
              {#if it.date}<span class="d num">{it.date}</span>{/if}
              {#if it.amount}<span class="a num">{it.amount}</span>{/if}
            </div>
          {/each}
        </div>
      {/each}
      {#if text.trim() && !flat.length && !pending}
        <p class="none">Nothing matches “{text.trim()}”. Try a supplier name, an exact amount or a date like Dec 14.</p>
      {/if}
    </div>
  </div>
{/if}

<style>
  .pill,
  .bar > span {
    pointer-events: auto;
  }
  .pill {
    position: absolute;
    left: 50%;
    top: 1px;
    height: var(--c-l);
    width: 176px;
    margin-left: -88px;
    border-radius: 99px;
    background: linear-gradient(175deg, var(--graphite), var(--graphite-2));
    color: var(--on-graphite-2);
    font-size: var(--t-body);
    display: flex;
    align-items: center;
    gap: 10px;
    padding-left: 4px;
    box-shadow: var(--sh-dark);
  }
  .pill.gone {
    visibility: hidden;
  }
  .pill span,
  .bar > span {
    width: 34px;
    height: 34px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    flex: none;
    background: var(--orb-pearl);
    color: var(--on-pearl);
  }
  .veil {
    pointer-events: auto;
    position: fixed;
    inset: 0;
    z-index: 1;
    background: var(--scrim);
  }
  .surface {
    pointer-events: auto;
    position: absolute;
    z-index: 2;
    left: 50%;
    top: 1px;
    width: min(520px, calc(100% - 24px));
    transform: translateX(-50%);
    max-height: min(560px, calc(100% - 20px));
    display: flex;
    flex-direction: column;
    border-radius: 30px;
    background: var(--sheet);
    box-shadow: var(--sh-sheet);
    overflow: hidden;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 10px;
    height: var(--c-l);
    flex: none;
    padding: 0 14px 0 4px;
    border-radius: 99px;
    background: linear-gradient(175deg, var(--graphite), var(--graphite-2));
    color: var(--on-graphite);
    box-shadow: var(--sh-dark);
  }
  input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    color: inherit;
    font-size: var(--t-lead);
    user-select: text;
    -webkit-user-select: text;
  }
  input::placeholder {
    color: var(--on-graphite-2);
  }
  .bar:focus-within {
    outline: 2px solid var(--focus);
    outline-offset: -2px;
  }
  input:focus-visible {
    outline: none;
  }
  kbd {
    font: 560 var(--t-micro) var(--sans);
    color: var(--on-graphite-2);
  }
  .list {
    overflow: auto;
    overscroll-behavior: contain;
    padding: 4px 8px 10px;
    min-height: 0;
  }
  h3 {
    font-size: var(--t-micro);
    font-weight: 560;
    color: var(--ink-3);
    padding: 10px 12px 4px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 11px;
    min-height: 44px;
    padding: 5px 12px 5px 8px;
    border-radius: 16px;
    scroll-margin: 28px;
  }
  .row.on {
    background: var(--sheet-2);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  .ic {
    width: 32px;
    height: 32px;
    flex: none;
    display: grid;
    place-items: center;
    border-radius: 50%;
    background: var(--orb-pearl);
    color: var(--on-pearl);
    box-shadow: var(--sh-orb);
  }
  .t {
    flex: 1;
    min-width: 0;
    display: grid;
  }
  .t > * {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .t b {
    font-weight: 560;
  }
  .t small,
  .d {
    font-size: var(--t-micro);
    color: var(--ink-3);
  }
  .a {
    font-weight: 560;
    min-width: 82px;
    text-align: right;
  }
  .none {
    color: var(--ink-2);
    padding: 16px 12px;
  }
</style>
