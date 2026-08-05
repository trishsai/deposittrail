<script lang="ts">
  import { hero } from '../design/shape';
  import { stage as s, resize } from './geometry.svelte';
  import Search from '../search/Search.svelte';
  import Tour from '../tour/Tour.svelte';
  let { search = true }: { search?: boolean } = $props();
  let w = $state(0),
    h = $state(0);
  $effect(() => {
    if (w && h) resize(w, h);
  });
  const nest = $derived({ w: s.nestW, h: s.nestH, from: s.shelfY + 62 });
  const notch = $derived(s.tour ? { ...s.notch, cx: s.notch.cx + 42, half: 130 } : s.notch);
  const outer = $derived(s.nestW ? hero(s.w, s.h, { r: 52, notch, nest }) : '');
  const shelf = $derived(s.nestW ? hero(s.w, s.h, { r: 52, nest }, s.shelfY) : '');
</script>

<div class="base" bind:clientWidth={w} bind:clientHeight={h} aria-hidden="true">
  {#if outer}<svg class="halo" width={s.w} height={s.h}>
      <path d={outer} fill="none" stroke="var(--ring-soft)" stroke-width="13" />
    </svg>
    <div class="satin" style:clip-path={`path('${outer}')`}><div class={['amb', s.tint && 'lit']}></div></div>{/if}
</div>
<div class="over" aria-hidden="true">
  {#if shelf}<div class="shelf" style:clip-path={`path('${shelf}')`}>
      <div class="glow" style:transform="translateY({s.shelfY}px)"></div>
      <div class={['amb low', s.tint && 'lit']}></div>
    </div>
    <svg class="halo" width={s.w} height={s.h}>
      <path d={shelf} fill="none" stroke="var(--shelf-edge)" stroke-width="1.3" />
    </svg>{/if}
</div>
<div class="chrome">
  {#if search}<Search /><Tour />{/if}
</div>

<style>
  /* Display type grows with the stage, so a large window does not leave the headline lost. */
  :global(.main .say h1),
  :global(.main .statement) {
    font-size: clamp(var(--t-display), 3.9cqi, 4.5rem);
  }
  :global(.main .content .say) {
    width: min(calc(100% - 330px), max(440px, 40cqi));
  }
  :global(.main .say p) {
    font-size: clamp(0.9375rem, 1.02cqi, 1.125rem);
  }
  .base,
  .over,
  .chrome {
    grid-area: hero;
    position: relative;
    pointer-events: none;
  }
  .base {
    z-index: 0;
  }
  .over {
    z-index: 2;
  }
  .chrome {
    z-index: 4;
    min-height: 0;
  }
  /* The open tour list stands above everything on the stage. */
  .chrome:has(:global(.tour [aria-expanded='true'])) {
    z-index: 30;
  }
  .halo {
    position: absolute;
    inset: 0;
    overflow: visible;
  }
  .satin {
    position: absolute;
    inset: 0;
    background:
      radial-gradient(46% 34% at 8% 10%, var(--satin-light) 10%, transparent 100%),
      radial-gradient(40% 22% at 2% 49%, var(--satin-light) 0%, transparent 100%),
      radial-gradient(34% 20% at 100% 47%, var(--satin-light-2), transparent 100%),
      radial-gradient(40% 26% at 96% 32%, var(--satin-shade), transparent 100%),
      radial-gradient(50% 22% at 52% 29%, var(--satin-shade-2), transparent 100%), var(--satin-base);
  }
  .amb {
    position: absolute;
    inset: 0;
    opacity: 0;
    transition: opacity var(--d-camera) ease;
    background: radial-gradient(54% 40% at 82% 24%, color-mix(in oklab, var(--cat) 24%, transparent), transparent 100%);
  }
  .amb.lit {
    opacity: 1;
  }
  .amb.low {
    background: radial-gradient(64% 52% at 0% 100%, color-mix(in oklab, var(--cat) 26%, transparent), transparent 100%);
  }
  .shelf {
    position: absolute;
    inset: 0;
    background: var(--shelf);
  }
  .glow {
    position: absolute;
    left: 0;
    right: 0;
    height: 150px;
    background:
      radial-gradient(22% 90% at 27% 0%, rgba(236, 206, 192, 0.8), transparent 100%),
      radial-gradient(22% 100% at 49% 0%, rgba(206, 197, 160, 0.72), transparent 100%),
      radial-gradient(26% 100% at 76% 0%, rgba(200, 208, 238, 0.75), transparent 100%);
  }
  :global([data-theme='dark']) .glow {
    opacity: 0.22;
  }
</style>
