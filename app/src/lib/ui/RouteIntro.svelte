<script lang="ts">
  // The route before there are any figures: four named stages and no amounts. On first run the
  // last gap closes once; with no records it stays open and dashed.
  import type { RouteLink, StageKind } from '../api/types';
  import Icon from './Icon.svelte';
  import { cardWidth, centres, stageLook } from './route';
  let {
    width,
    height,
    clear = 240,
    empty = false,
    play = false,
    part,
  }: {
    width: number;
    height: number;
    clear?: number;
    empty?: boolean;
    play?: boolean;
    /** Cards stand behind the shelf; the line runs along its lip, so it is drawn above it. */
    part: 'cards' | 'line';
  } = $props();

  const stages: { kind: StageKind; name: string; line: string }[] = [
    { kind: 'sale', name: 'Sale', line: 'What you sold' },
    { kind: 'processor', name: 'Processor', line: 'Fees come out' },
    { kind: 'payout', name: 'Payout', line: 'Money on its way' },
    { kind: 'bank', name: 'Bank', line: 'What landed' },
  ];
  const link = (state: RouteLink['state']) => ({ state, difference: { minor: 0, currency: 'USD' }, explanation: '' });
  // Lay the cards out as they end up: together on first run, apart while there is nothing yet.
  const links = $derived([link('matched'), link('matched'), link(empty ? 'missing' : 'matched')]);
  const cw = $derived(Math.min(Math.max(236, width * 0.19), Math.max(cardWidth(links, width), 132))),
    vis = $derived(Math.max(96, Math.min(cw * 1.08, height - clear))),
    xs = $derived(centres(4, links, cw));
  const drop = [0.28, 0.17, 0.08, 0];
</script>

{#if part === 'cards'}
  <div class={['intro', play && 'play', empty && 'empty']} style:--cw="{cw}px" style:--vis="{vis}px" aria-hidden="true">
    {#each stages as s, i (s.kind)}
      <div
        class={['card', 'c' + i]}
        style:z-index={i + 1}
        style:--x="{xs[i]}px"
        style:--y="{drop[i]! * Math.max(0, vis - 96)}px"
      >
        <span class="mat {stageLook[s.kind].mat}"></span>
        <span class="face"><b>{s.name}</b><small>{s.line}</small></span>
        {#if i === 3}<span class="ic"><Icon name={stageLook[s.kind].icon} size={20} w={1.7} /></span>{/if}
      </div>
    {/each}
  </div>
{:else}
  <div class={['line', play && 'play']} style:top="{height}px" aria-hidden="true">
    {#each [0, 1, 2] as i (i)}
      <i
        class={['seg', empty && i === 2 && 'open', !empty && i === 2 && 'closing']}
        style:left="{width / 2 + xs[i]!}px"
        style:width="{xs[i + 1]! - xs[i]!}px"
      ></i>
    {/each}
    {#each xs as x, i (i)}<b style:left="{width / 2 + x}px" class={[empty && 'void']}></b>{/each}
  </div>
{/if}

<style>
  .intro {
    position: absolute;
    inset: 0;
    overflow: hidden;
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
    transform: translate3d(var(--x), var(--y), 0);
    color: var(--on-mat);
  }
  .mat {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.95);
  }
  .face {
    position: absolute;
    left: 16px;
    top: 13px;
    width: calc(var(--cw) * 0.67 - 22px);
    display: grid;
    gap: 3px;
  }
  .c3 .face {
    width: auto;
    right: 40px;
  }
  .face b {
    font: 360 var(--t-lead)/1.2 var(--serif);
  }
  .face small {
    font-size: var(--t-micro);
    color: color-mix(in srgb, var(--on-mat) 72%, transparent);
    line-height: 1.3;
  }
  .ic {
    position: absolute;
    right: 15px;
    top: 13px;
  }
  .empty .card {
    box-shadow: none;
    color: var(--ink);
  }
  .empty .mat {
    background: color-mix(in srgb, var(--satin-base) 55%, var(--pearl));
    box-shadow: none;
    outline: 1.5px dashed var(--ink-faint);
    outline-offset: -2px;
  }
  .empty small {
    color: var(--ink-3);
  }
  .line {
    position: absolute;
    left: 0;
    right: 0;
    height: 0;
    z-index: 3;
    pointer-events: none;
  }
  .seg {
    position: absolute;
    top: -1px;
    height: 2px;
    background: var(--graphite);
    transform-origin: 0 50%;
  }
  .seg.open {
    background: repeating-linear-gradient(90deg, var(--ink-faint) 0 5px, transparent 5px 10px);
  }
  .line b {
    position: absolute;
    width: 12px;
    height: 12px;
    margin: -6px;
    border-radius: 50%;
    background: var(--graphite);
    box-shadow: 0 0 0 3px var(--shelf);
  }
  .line b.void {
    background: var(--shelf);
    box-shadow:
      inset 0 0 0 2px var(--ink-faint),
      0 0 0 3px var(--shelf);
  }
  /* One sequence of 1.2 s: the cards rise, then the bank card closes the gap. */
  .play .card {
    animation: rise 620ms var(--drawer) both;
  }
  .play .c1 {
    animation-delay: 70ms;
  }
  .play .c2 {
    animation-delay: 140ms;
  }
  .play .c3 {
    animation:
      rise-apart 620ms var(--drawer) 210ms both,
      close 480ms var(--drawer) 720ms forwards;
  }
  .play .closing {
    animation: draw 420ms var(--drawer) 780ms both;
  }
  @keyframes rise {
    from {
      transform: translate3d(0, calc(var(--vis) + 40px), 0);
    }
    to {
      transform: translate3d(var(--x), var(--y), 0);
    }
  }
  @keyframes rise-apart {
    from {
      transform: translate3d(0, calc(var(--vis) + 40px), 0);
    }
    to {
      transform: translate3d(calc(var(--x) + var(--cw) * 0.46), var(--y), 0);
    }
  }
  @keyframes close {
    from {
      transform: translate3d(calc(var(--x) + var(--cw) * 0.46), var(--y), 0);
    }
    to {
      transform: translate3d(var(--x), var(--y), 0);
    }
  }
  @keyframes draw {
    from {
      transform: scaleX(0);
    }
  }
</style>
