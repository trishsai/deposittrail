<script lang="ts">
  // The inside of every evidence surface: satin lead panel, detail in soft wells, one row of decisions.
  // `size` picks the width; the height follows the content unless `fill` asks for all of it.
  import type { Snippet } from 'svelte';
  import { sheetShape, type SheetSize } from '../stage/layers.svelte';
  import Panel from './Panel.svelte';
  import { edges } from '../design/edges';
  let {
    title,
    sub = '',
    figure = '',
    size = 'large',
    fill = false,
    ready = true,
    lead,
    children,
    side,
    footer,
  }: {
    title: string;
    sub?: string;
    figure?: string;
    size?: SheetSize;
    fill?: boolean;
    ready?: boolean;
    lead?: Snippet;
    children?: Snippet;
    side?: Snippet;
    footer?: Snippet;
  } = $props();
  sheetShape(() => ({ size, ready, fill }));
</script>

<div class="sheet-q">
  <div class={['sf', side && 'two', fill && 'fill', size]}>
    <div class="cols">
      <div class="col">
        <div class="head">
          <Panel
            class="sf-lead"
            r={size === 'small' ? 34 : 40}
            fill="radial-gradient(75% 130% at 100% 0%, var(--wash), var(--wash-2) 46%, transparent), var(--satin)"
            edge="var(--ring-soft)"
          >
            <h1>{title}</h1>
            {#if figure}<b class="fig num">{figure}</b>{/if}
            {#if sub}<p>{sub}</p>{/if}
            {@render lead?.()}
          </Panel>
        </div>
        <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
        <div class="sf-body" {@attach edges} tabindex="0" role="region" aria-label="{title}, details">
          {@render children?.()}
        </div>
      </div>
      {#if side}<aside class="sf-side" {@attach edges}>{@render side()}</aside>{/if}
    </div>
    {#if footer}<footer>{@render footer()}</footer>{/if}
  </div>
</div>

<style>
  .sheet-q {
    height: 100%;
    container: sheet / inline-size;
  }
  :global(.sheetbox.hug) .sheet-q {
    height: auto;
  }
  .sf {
    display: flex;
    flex-direction: column;
    max-height: var(--sheet-max, 100%);
    min-height: var(--sheet-min, 0);
    padding: 12px 12px 14px;
    color: var(--ink);
    --field-fill: var(--field-sunk);
  }
  .fill {
    height: 100%;
  }
  .cols {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    gap: 14px;
  }
  .col {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .head {
    flex: none;
  }
  .head :global(.sf-lead) {
    padding: 24px 80px 22px 28px;
  }
  .two .head :global(.sf-lead) {
    padding-right: 28px;
  }
  h1 {
    font-size: var(--t-big);
    font-weight: 600;
    letter-spacing: -0.032em;
    line-height: 1.12;
    max-width: 24em;
    text-wrap: balance;
    overflow-wrap: break-word;
  }
  .small h1 {
    font-size: var(--t-figure);
  }
  .fig {
    display: block;
    margin-top: 6px;
    font-size: var(--t-hero-figure);
    font-weight: 600;
    letter-spacing: -0.042em;
    line-height: 1.1;
  }
  p {
    color: var(--ink-2);
    margin-top: 8px;
    max-width: 78ch;
  }
  .sf-body {
    flex: 1 1 auto;
    min-height: 0;
    overflow: auto;
    overscroll-behavior: contain;
    padding: 12px 0 0;
  }
  .sf-body:empty {
    display: none;
  }
  .fill .sf-body {
    display: flex;
    flex-direction: column;
  }
  .sf-side {
    flex: none;
    width: 320px;
    min-height: 0;
    overflow: auto;
    padding-top: 58px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .sf-side > :global(*) {
    flex: none;
  }
  .sf-side :global(.panel.pad) {
    padding: 18px 22px;
  }
  footer {
    flex: none;
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 12px 6px 0;
  }
  /* Defaults for what a sheet holds. They weigh less than any rule of the sheet itself. */
  :global(:where(.sf) h2:not(_)) {
    font-size: var(--t-lead);
    font-weight: 600;
    letter-spacing: -0.02em;
    margin: 0 0 8px;
  }
  :global(:where(.sf) table) {
    width: 100%;
    border-collapse: collapse;
  }
  :global(:where(.sf) th),
  :global(:where(.sf) td) {
    text-align: left;
    padding: 9px 10px 9px 0;
    border-bottom: 1px solid var(--line);
    font-weight: 560;
    vertical-align: top;
  }
  :global(:where(.sf) tbody tr:last-child > *) {
    border-bottom: 0;
  }
  :global(:where(.sf) thead th) {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .sf :global(:is(th, td).r) {
    text-align: right;
    padding-right: 0;
    padding-left: 10px;
    white-space: nowrap;
  }
  .sf :global(.dim),
  .sf :global(.note) {
    color: var(--ink-3);
    font-size: var(--t-label);
    max-width: 74ch;
  }
  .sf :global(.problem) {
    color: var(--st-late);
    font-size: var(--t-label);
  }
  /* A list of facts: what on the left, the figure or action on the right. */
  .sf :global(.line) {
    position: relative;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    padding: 10px 0;
    text-align: left;
  }
  .sf :global(.line + .line) {
    box-shadow: inset 0 1px 0 var(--line);
  }
  .sf :global(.line > :first-child) {
    min-width: 0;
    overflow-wrap: break-word;
  }
  .sf :global(.line small) {
    display: block;
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .sf :global(.line > b) {
    white-space: nowrap;
  }
  /* Short windows: a tighter lead panel, so the detail keeps most of the sheet. */
  @media (max-height: 700px) {
    .head :global(.sf-lead) {
      padding-block: 16px 14px;
    }
    h1 {
      font-size: var(--t-figure);
    }
    .fig {
      margin-top: 2px;
      font-size: var(--t-big);
    }
    p {
      margin-top: 4px;
    }
  }
  /* Narrow sheets: the side column follows the detail and the whole sheet scrolls. */
  @container sheet (max-width: 860px) {
    .two {
      overflow: auto;
    }
    .two .cols {
      flex: none;
      flex-direction: column;
    }
    .two .col,
    .two .sf-body,
    .two .sf-side {
      flex: none;
      overflow: visible;
    }
    .two .head :global(.sf-lead) {
      padding-right: 80px;
    }
    .two .sf-side {
      width: auto;
      padding: 0;
    }
    .two footer {
      position: sticky;
      bottom: -14px;
      margin-top: auto;
      margin-inline: -12px;
      padding: 12px 18px 14px;
    }
    /* What scrolls under the buttons fades out before it reaches them. */
    .two footer::before {
      content: '';
      position: absolute;
      inset: -18px 0 0;
      z-index: -1;
      background: var(--foot);
      -webkit-mask-image: linear-gradient(transparent, #000 26px);
      mask-image: linear-gradient(transparent, #000 26px);
      pointer-events: none;
    }
  }
</style>
