<script lang="ts">
  // A small guide for the sample business. It sits beside search, where no section puts
  // anything, and opens as a narrow list below itself.
  import type { TourScenario } from '../api/types';
  import { openRef } from '../evidence/open';
  import { stage } from '../stage/geometry.svelte';
  import { layers } from '../stage/layers.svelte';
  import { goto, sectionId } from '../stage/navigate.svelte';
  import { app } from '../state/app.svelte';
  import { query } from '../state/query.svelte';
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';
  import { saveTour, showTour, tour } from './state.svelte';
  import { edges } from '../design/edges';

  const q = query('sample_tour', () => (app.business?.is_sample ? { business_id: app.business.id } : null));
  const stops = $derived(app.business?.is_sample ? (q.data ?? []) : []);
  const done = $derived(stops.filter((s) => tour.seen.includes(s.id)).length);
  const shown = $derived(stops.length > 0 && !tour.hidden);
  $effect(() => {
    stage.tour = shown;
    return () => (stage.tour = false);
  });
  let open = $state(false),
    toggle: HTMLButtonElement | undefined = $state();

  async function showMe(s: TourScenario) {
    if (!tour.seen.includes(s.id)) tour.seen.push(s.id);
    saveTour();
    open = false;
    await goto(sectionId(s.section), s.ref ? { ref: s.ref } : null);
    if (s.ref) void openRef(toggle ?? null, s.ref, s.title);
  }
  const close = () => {
    open = false;
    toggle?.focus();
  };
  // A sheet takes the whole window, so the list folds away rather than cover its close button.
  $effect(() => {
    if (layers.list.length) open = false;
  });
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && open && !layers.list.length && close()} />

{#if shown}
  <div class="tour">
    <button
      bind:this={toggle}
      class="tab key"
      aria-label="Sample tour, {done} of {stops.length} opened"
      aria-expanded={open}
      onclick={() => (open = !open)}
    >
      <Icon name="spark" size={13} w={2} />Tour
    </button>
    {#if open}
      <div class="list" role="region" aria-label="Sample tour">
        <header>
          <h2>Things to check</h2>
          <span class="num count">{done} of {stops.length}</span>
          <button
            onclick={() => {
              open = false;
              showTour(false);
            }}
          >
            Close tour
          </button>
        </header>
        <p>The sample bakery has these planted in its records. Settings can bring this list back.</p>
        <ol {@attach edges}>
          {#each stops as s (s.id)}
            {const seen = $derived(tour.seen.includes(s.id))}
            <li class={{ seen }}>
              <i aria-hidden="true">
                {#if seen}<Icon name="check" size={13} w={2.4} />{/if}
              </i>
              <div>
                <b>
                  {s.title}{#if seen}<span class="vh">, opened</span>{/if}
                </b>
                <small>{s.look_for}</small>
              </div>
              <Button size="s" onclick={() => showMe(s)}>Show me</Button>
            </li>
          {/each}
        </ol>
      </div>
    {/if}
  </div>
{/if}

<style>
  .tour {
    position: absolute;
    top: 7px;
    left: calc(50% + 96px);
    pointer-events: auto;
  }
  .tab::after {
    content: '';
    position: absolute;
    inset: -4px 0;
  }
  .tab {
    position: relative;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    white-space: nowrap;
    padding: 0 12px;
    border-radius: 99px;
    background: var(--pearl);
    color: var(--on-pearl);
    font-size: var(--t-micro);
    font-weight: 600;
    box-shadow: var(--sh-orb);
  }
  .list {
    position: absolute;
    top: 38px;
    left: 50%;
    translate: -62% 0;
    width: min(372px, calc(100vw - 140px));
    max-height: min(520px, calc(100vh - 140px));
    display: grid;
    grid-template-rows: auto auto minmax(0, 1fr);
    padding: 18px 14px 0;
    border-radius: 30px;
    background: var(--sheet);
    box-shadow: var(--sh-sheet);
  }
  header {
    display: flex;
    align-items: baseline;
    gap: 12px;
    padding: 0 6px;
  }
  h2 {
    flex: 1;
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.02em;
  }
  .count {
    font-size: var(--t-micro);
    color: var(--ink-3);
  }
  header button {
    min-height: 28px;
    font-size: var(--t-micro);
    color: var(--ink-2);
    text-decoration: underline;
    text-decoration-color: var(--ink-faint);
    text-underline-offset: 3px;
  }
  .list > p {
    font-size: var(--t-micro);
    color: var(--ink-3);
    padding: 4px 6px 6px;
  }
  ol {
    overflow: auto;
    overscroll-behavior: contain;
    padding-bottom: 12px;
  }
  li {
    display: grid;
    grid-template-columns: 20px minmax(0, 1fr) auto;
    gap: 10px;
    align-items: center;
    padding: 10px 6px;
    box-shadow: inset 0 1px 0 var(--line);
  }
  i {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    box-shadow: inset 0 0 0 1.5px var(--ink-faint);
  }
  .seen i {
    background: var(--st-ok-bg);
    color: var(--st-ok);
    box-shadow: none;
  }
  b {
    display: block;
    font-weight: 560;
    line-height: 1.3;
    text-wrap: balance;
  }
  small {
    display: block;
    font-size: var(--t-micro);
    color: var(--ink-3);
    line-height: 1.4;
  }
</style>
