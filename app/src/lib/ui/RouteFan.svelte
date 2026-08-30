<script lang="ts">
  import type { RouteLink, RouteStage } from '../api/types';
  import { day, money } from '../format';
  import Icon from './Icon.svelte';
  import { broken, cardWidth, centres, LAP, stageLook } from './route';
  // The stages of one amount fan out over the shelf. An unresolved link pulls the fan apart
  // at that exact stage and names the difference in the opening it leaves.
  let {
    stages,
    links,
    focus = $bindable(0),
    width,
    height,
    clear = 206,
    onopen,
  }: {
    stages: RouteStage[];
    links: RouteLink[];
    focus?: number;
    width: number;
    height: number;
    /** Height from the top of the stage that text above the fan occupies. Cards stay below it. */
    clear?: number;
    onopen?: (s: RouteStage, el: HTMLElement) => void;
  } = $props();
  const cw = $derived(cardWidth(links, width)),
    vis = $derived(Math.max(92, Math.min(cw * 1.08, height - clear))),
    xs = $derived(centres(stages.length, links, cw));
  // Cards further from the front sit lower, but never so low that their name is lost under the shelf.
  const drop = $derived.by(() => {
    const room = Math.max(0, vis - 92);
    return [0, Math.min(vis * 0.17, room * 0.4), Math.min(vis * 0.28, room * 0.7), Math.min(vis * 0.36, room)];
  });
  // How much of a card its neighbour toward the front leaves uncovered.
  const strip = (i: number) =>
    i === focus || broken(links[i < focus ? i : i - 1]) ? cw - (i === focus ? 58 : 32) : cw * LAP - 24;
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
  class={['fan', vis < 134 && 'short']}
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
      class={['card stand', i === focus && 'front', i > focus && 'right', !s.amount && 'void']}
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
      <span class="face">
        <span class="hd" style:width="{strip(i)}px"><span class="ti">{s.title}</span><em>{when(s)}</em></span>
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
    color: var(--on-mat);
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
  .face {
    position: absolute;
    left: 16px;
    right: 12px;
    top: 13px;
    display: grid;
    justify-items: start;
    gap: 7px;
  }
  .hd {
    display: flex;
    flex-wrap: wrap;
    column-gap: 0.3em;
    font: 360 var(--t-lead)/1.2 var(--serif);
    letter-spacing: -0.005em;
  }
  .ti {
    max-width: 100%;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  .hd em {
    font-style: normal;
    color: color-mix(in srgb, var(--on-mat) 80%, transparent);
    white-space: nowrap;
  }
  .ic {
    position: absolute;
    right: 15px;
    top: 13px;
    opacity: 0.86;
  }
  .card:not(.front) .ic {
    display: none;
  }
  .bd {
    opacity: 0;
    transition: opacity var(--d-move) ease;
  }
  .short .bd small {
    display: none;
  }
  .front .bd {
    opacity: 1;
  }
  .bd b {
    display: block;
    font-weight: 600;
    font-size: var(--t-title);
    letter-spacing: -0.028em;
    word-spacing: 0.04em;
    line-height: 1.2;
  }
  .bd small {
    display: block;
    font-size: var(--t-micro);
    color: color-mix(in srgb, var(--on-mat) 80%, transparent);
    margin-top: 2px;
  }
  .right .face {
    justify-items: end;
    text-align: right;
  }
  .right .hd {
    justify-content: flex-end;
  }
  .front.right .face {
    justify-items: start;
    text-align: left;
    right: 40px;
  }
  .front.right .hd {
    justify-content: flex-start;
  }
  .void .mat {
    background: color-mix(in srgb, var(--satin-base) 45%, #f6f6f8);
    outline: 1.5px dashed color-mix(in srgb, var(--on-mat) 40%, transparent);
    outline-offset: -2px;
  }
  :global([data-theme='dark']) .void {
    color: var(--ink);
  }
  :global([data-theme='dark']) .void .mat {
    background: linear-gradient(170deg, #14233b, #0c1628);
    box-shadow: none;
    outline-color: rgba(150, 214, 243, 0.42);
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
