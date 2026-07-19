<script lang="ts">
  import type { RouteLink, RouteStage } from '../api/types';
  import { day, money, unbroken } from '../format';
  import Icon from './Icon.svelte';
  import { cardWidth, centres, stageLook } from './route';
  // The stages of one amount fan out over the shelf. An unresolved link pulls the fan apart
  // at that exact stage and names the difference in the opening it leaves.
  let {
    stages,
    links,
    focus = $bindable(0),
    width,
    height,
    onopen,
  }: {
    stages: RouteStage[];
    links: RouteLink[];
    focus?: number;
    width: number;
    height: number;
    onopen?: (s: RouteStage, el: HTMLElement) => void;
  } = $props();
  const cw = $derived(cardWidth(links, width)),
    vis = $derived(Math.min(cw * 1.08, height - 206)),
    xs = $derived(centres(stages.length, links, cw));
  const drop = $derived([0, vis * 0.17, vis * 0.28, vis * 0.36]);
  let els: HTMLElement[] = $state([]),
    entered = $state(false);
  $effect(() => {
    const t = setTimeout(() => (entered = true), 60);
    return () => clearTimeout(t);
  });
  const click = (i: number) => {
    if (i === focus) onopen?.(stages[i]!, els[i]!);
    else focus = i;
  };
  const key = (e: KeyboardEvent) => {
    const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    focus = Math.max(0, Math.min(stages.length - 1, focus + d));
    els[focus]?.focus();
  };
  const when = (s: RouteStage) => (s.date ? (s.amount ? '' : 'Due ') + day(s.date) : '');
  const amount = (s: RouteStage) => (s.amount ? money(s.amount) : s.stage === 'bank' ? 'Not landed' : 'No record');
</script>

<div
  class={['fan', vis < 170 && 'tight']}
  style:--cw="{cw}px"
  style:--vis="{vis}px"
  role="toolbar"
  tabindex="-1"
  aria-label="Money route, from sale to bank"
  onkeydown={key}
>
  {#each stages as s, i (s.stage)}
    <button
      bind:this={els[i]}
      class={['card', i === focus && 'front', i > focus && 'right', !s.amount && 'void']}
      tabindex={i === focus ? 0 : -1}
      style:z-index={10 - Math.abs(i - focus)}
      style:--x="{xs[i]}px"
      style:--y="{entered ? drop[Math.min(3, Math.abs(i - focus))] : vis + 30}px"
      style:--sc={1 - Math.min(Math.abs(i - focus), 2) * 0.045}
      aria-label="{s.title}: {amount(s)}{s.date ? ', ' + day(s.date) : ''}. {s.note ?? s.source_label}"
      aria-pressed={i === focus}
      onclick={() => click(i)}
    >
      <span class="mat {stageLook[s.stage].mat}"></span>
      <span class="tx">
        <span class="hd">{unbroken(s.title)} <em>{when(s)}</em></span>
        <span class="bd"><b class="num">{amount(s)}</b><small>{s.source_label}</small></span>
      </span>
      <span class="ic"><Icon name={stageLook[s.stage].icon} size={20} w={1.7} /></span>
    </button>
  {/each}
</div>

<style>
  .fan {
    position: absolute;
    inset: 0;
    overflow: hidden;
    padding: 0;
  }
  .card {
    position: absolute;
    left: 50%;
    bottom: -40px;
    width: var(--cw);
    height: calc(var(--vis) + 40px);
    margin-left: calc(var(--cw) / -2);
    border-radius: 26px;
    box-shadow: var(--sh-card);
    transform: translate3d(var(--x), var(--y), 0) scale(var(--sc));
    transform-origin: 50% 100%;
    transition: transform var(--d-open) var(--drawer);
    color: #1a1a1b;
  }
  .mat {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.95),
      inset 1px 0 0 rgba(255, 255, 255, 0.45),
      inset -1px 0 0 rgba(255, 255, 255, 0.45);
  }
  .tx {
    position: absolute;
    left: 17px;
    top: 15px;
    right: 12px;
    display: block;
  }
  /* The next card covers a third of this one, so its words stay in the part that shows. */
  .hd {
    display: block;
    max-width: calc(var(--cw) * 0.67 - 26px);
    min-height: 1.2em;
    padding-right: 4px;
    font: 360 1rem/1.2 var(--serif);
    letter-spacing: -0.005em;
    text-wrap: balance;
  }
  .hd em {
    display: inline-block;
    font-style: normal;
    color: rgba(26, 26, 27, 0.5);
  }
  .front .hd {
    max-width: calc(var(--cw) - 52px);
  }
  .ic {
    position: absolute;
    right: 15px;
    top: 14px;
    opacity: 0.86;
  }
  .bd {
    display: block;
    margin-top: 10px;
    opacity: 0;
    transition: opacity var(--d-move) ease;
  }
  .front .bd {
    opacity: 1;
  }
  .bd b {
    display: block;
    font-weight: 600;
    font-size: 1.375rem;
    letter-spacing: -0.028em;
    word-spacing: 0.04em;
    line-height: 1.2;
  }
  .bd small {
    display: block;
    font-size: var(--t-micro);
    color: rgba(26, 26, 27, 0.66);
    margin-top: 2px;
  }
  .right .hd {
    margin-left: auto;
    text-align: right;
    width: max-content;
  }
  /* A short stage has no room for the second line above the shelf. */
  .tight .bd {
    margin-top: 4px;
  }
  .tight .bd b {
    font-size: 1.125rem;
  }
  .tight .bd small {
    display: none;
  }
  .void .mat {
    background: rgba(255, 255, 255, 0.28);
    box-shadow: inset 0 0 0 1.5px rgba(70, 70, 86, 0);
    outline: 1.5px dashed rgba(60, 60, 74, 0.42);
    outline-offset: -2px;
  }
  :global([data-theme='dark']) .void {
    color: var(--ink);
  }
  :global([data-theme='dark']) .void .mat {
    background: rgba(255, 255, 255, 0.05);
    outline-color: rgba(255, 255, 255, 0.35);
  }
  :global([data-theme='dark']) .void em,
  :global([data-theme='dark']) .void small {
    color: var(--ink-3);
  }
  .card:focus-visible {
    outline-offset: -6px;
  }
  @media (hover: hover) {
    .card:not(.front):hover {
      transform: translate3d(var(--x), calc(var(--y) - 8px), 0) scale(var(--sc));
    }
  }
</style>
