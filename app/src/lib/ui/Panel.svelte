<script lang="ts">
  import { squircle, knobPanel } from '../design/shape';
  let {
    shape = 'squircle',
    r = 30,
    bite = 60,
    fill = 'var(--tile)',
    edge = 'var(--tile-edge)',
    ring = 0,
    ringColor = 'var(--ring)',
    /** The whole box opens what its one round button opens, so it also rises. */
    lift = false,
    class: cls = '',
    children,
    el = $bindable(),
    ...rest
  }: any = $props();
  let w = $state(0),
    h = $state(0),
    lamp: HTMLElement | undefined = $state();
  const path = $derived(
    w && h
      ? shape === 'squircle'
        ? squircle(w, h, r)
        : knobPanel(w, h, r, bite, shape === 'knob-tl' ? 'tl' : 'tr')
      : '',
  );
  // A soft lamp follows the pointer across the surface. Moved by transform alone.
  const follow = (e: PointerEvent) => {
    if (!lamp || e.pointerType !== 'mouse') return;
    const b = el.getBoundingClientRect();
    lamp.style.transform = `translate(${e.clientX - b.left}px, ${e.clientY - b.top}px)`;
  };
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class={['panel', lift && 'lift', cls]}
  bind:this={el}
  bind:clientWidth={w}
  bind:clientHeight={h}
  onpointermove={follow}
  {...rest}
>
  {#if path}
    {#if ring}<svg class="ring" width={w} height={h} aria-hidden="true">
        <path d={path} fill="none" stroke={ringColor} stroke-width={ring * 2} stroke-linejoin="round" />
      </svg>{/if}
    <svg class="cast" width={w} height={h} aria-hidden="true"><path d={path} fill="var(--cast)" /></svg>
    <div class="fill" style:background={fill} style:clip-path={`path('${path}')`}>
      <i class="lamp" bind:this={lamp}></i>
    </div>
    <svg class="edge" width={w} height={h} aria-hidden="true">
      {#if edge !== 'none'}<path d={path} fill="none" stroke={edge} stroke-width="1.2" />{/if}
      <path class="lit" d={path} fill="none" stroke="var(--edge-lit)" stroke-width="1.4" />
    </svg>
  {/if}
  {@render children?.()}
</div>

<style>
  .panel {
    position: relative;
    isolation: isolate;
  }
  .fill {
    position: absolute;
    inset: 0;
    z-index: -1;
  }
  .ring,
  .cast,
  .edge {
    position: absolute;
    inset: 0;
    z-index: -1;
    overflow: visible;
    pointer-events: none;
  }
  .ring,
  .cast {
    z-index: -2;
  }
  /* The shadow is painted once and only its opacity changes. */
  .cast {
    transform: translateY(7px) scale(0.985);
    transform-origin: 50% 100%;
    filter: blur(11px);
    opacity: 0;
    transition: opacity 220ms ease;
  }
  .lit {
    opacity: 0;
    transition: opacity 220ms ease;
  }
  .lamp {
    position: absolute;
    left: -210px;
    top: -210px;
    width: 420px;
    height: 420px;
    border-radius: 50%;
    background: radial-gradient(closest-side, var(--sheen), transparent);
    opacity: 0;
    transition: opacity 260ms ease;
    pointer-events: none;
  }
  .lift {
    transition: transform 160ms var(--arrive);
  }
  /* The round button reaches over the whole box. It must not shrink while pressed: that would pull its
     reach out from under the pointer. The box answers the press instead. */
  .lift :global(.orb)::after {
    content: '';
    position: absolute;
    inset: 0;
  }
  .lift :global(.orb:active) {
    transform: none;
  }
  @media (hover: hover) and (pointer: fine) {
    .panel:hover > .cast,
    .panel:hover > .edge > .lit,
    .panel:hover > .fill > .lamp {
      opacity: 1;
      transition-duration: 120ms;
    }
    .lift:hover {
      transform: translateY(-2px);
    }
    .lift:active {
      transform: translateY(0) scale(0.99);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .lamp {
      display: none;
    }
    .lift:hover {
      transform: none;
    }
  }
</style>
