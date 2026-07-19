<script lang="ts">
  // The inside of an evidence surface: satin lead panel, scrolling detail, one row of decisions.
  import type { Snippet } from 'svelte';
  import Panel from './Panel.svelte';
  let {
    title,
    sub = '',
    figure = '',
    lead,
    children,
    side,
    footer,
  }: {
    title: string;
    sub?: string;
    figure?: string;
    lead?: Snippet;
    children: Snippet;
    side?: Snippet;
    footer?: Snippet;
  } = $props();
</script>

<div class="sheet-q">
  <div class={['sf', side && 'two']}>
    <div class="head">
      <Panel class="sf-lead" r={40} fill="var(--satin)" edge="var(--ring-soft)">
        <h1>{title}</h1>
        {#if figure}<b class="fig num">{figure}</b>{/if}
        {#if sub}<p>{sub}</p>{/if}
        {@render lead?.()}
      </Panel>
    </div>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="sf-body" tabindex="0" role="region" aria-label="{title}, details">{@render children()}</div>
    {#if side}<aside class="sf-side">{@render side()}</aside>{/if}
    {#if footer}<footer>{@render footer()}</footer>{/if}
  </div>
</div>

<style>
  .sheet-q {
    height: 100%;
    container: sheet / inline-size;
  }
  .sf {
    height: 100%;
    display: grid;
    grid-template: 'head' auto 'body' minmax(0, 1fr) 'foot' auto / minmax(0, 1fr);
    padding: 12px 14px 14px 12px;
    color: var(--ink);
  }
  .two {
    grid-template:
      'head side' auto
      'body side' minmax(0, 1fr)
      'foot foot' auto / minmax(0, 1fr) 320px;
    column-gap: 14px;
  }
  .head {
    grid-area: head;
  }
  .head :global(.sf-lead) {
    padding: 26px 80px 24px 30px;
  }
  .two .head :global(.sf-lead) {
    padding-right: 30px;
  }
  h1 {
    font-size: 1.875rem;
    font-weight: 600;
    letter-spacing: -0.032em;
    line-height: 1.12;
    max-width: 24em;
    text-wrap: balance;
    overflow-wrap: break-word;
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
    grid-area: body;
    overflow: auto;
    min-height: 0;
    padding: 18px 20px 12px 30px;
    overscroll-behavior: contain;
  }
  .sf-side {
    grid-area: side;
    min-height: 0;
    overflow: auto;
    padding-top: 58px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  footer {
    grid-area: foot;
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 12px 8px 0 22px;
  }
  .sf :global(h2) {
    font-size: 1.0625rem;
    font-weight: 600;
    letter-spacing: -0.02em;
    margin: 0 0 8px;
  }
  .sf :global(table) {
    width: 100%;
    border-collapse: collapse;
    margin-bottom: 20px;
  }
  .sf :global(th),
  .sf :global(td) {
    text-align: left;
    padding: 9px 10px 9px 0;
    border-bottom: 1px solid var(--line);
    font-weight: 500;
    vertical-align: top;
  }
  .sf :global(thead th) {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  .sf :global(.r) {
    text-align: right;
    padding-right: 0;
    padding-left: 10px;
    white-space: nowrap;
  }
  .sf :global(.dim) {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
  /* Narrow sheets: the side column follows the detail and the whole sheet scrolls. */
  @container sheet (max-width: 860px) {
    .two {
      display: flex;
      flex-direction: column;
      overflow: auto;
    }
    .two .head :global(.sf-lead) {
      padding-right: 80px;
    }
    .two .sf-body,
    .two .sf-side {
      flex: none;
      overflow: visible;
    }
    .two .sf-side {
      padding: 0 20px 8px 30px;
    }
    .two footer {
      position: sticky;
      bottom: 0;
      margin-top: auto;
      padding-bottom: 2px;
      background: var(--sheet);
    }
  }
</style>
