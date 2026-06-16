<script lang="ts">
  import { squircle, knobPanel } from '../design/shape';
  let {
    shape = 'squircle',
    r = 34,
    bite = 76,
    fill = 'var(--tile)',
    edge = 'var(--tile-edge)',
    ring = 0,
    ringColor = 'var(--ring)',
    class: cls = '',
    children,
    el = $bindable(),
    ...rest
  }: any = $props();
  let w = $state(0),
    h = $state(0);
  const path = $derived(
    w && h
      ? shape === 'squircle'
        ? squircle(w, h, r)
        : knobPanel(w, h, r, bite, shape === 'knob-tl' ? 'tl' : 'tr')
      : '',
  );
</script>

<div class="panel {cls}" bind:this={el} bind:clientWidth={w} bind:clientHeight={h} {...rest}>
  {#if path}
    {#if ring}<svg class="ring" width={w} height={h} aria-hidden="true">
        <path d={path} fill="none" stroke={ringColor} stroke-width={ring * 2} stroke-linejoin="round" />
      </svg>{/if}
    <div class="fill" style:background={fill} style:clip-path={`path('${path}')`}></div>
    {#if edge !== 'none'}<svg class="edge" width={w} height={h} aria-hidden="true">
        <path d={path} fill="none" stroke={edge} stroke-width="1.2" />
      </svg>{/if}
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
  .edge {
    position: absolute;
    inset: 0;
    z-index: -1;
    overflow: visible;
    pointer-events: none;
  }
  .ring {
    z-index: -2;
  }
</style>
