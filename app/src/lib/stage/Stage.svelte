<script lang="ts">
  import { hero } from '../design/shape';
  import { stage as s, resize } from './geometry.svelte';
  import Search from '../search/Search.svelte';
  import Tour from '../tour/Tour.svelte';
  import Fall from '../ui/Fall.svelte';
  let { search = true }: { search?: boolean } = $props();
  let w = $state(0),
    h = $state(0);
  $effect(() => {
    if (w && h) resize(w, h);
  });
  const nest = $derived({ w: s.nestW, h: s.nestH, from: s.shelfY + 56 });
  const notch = $derived(s.tour ? { ...s.notch, cx: s.notch.cx + 38, half: 118 } : s.notch);
  const outer = $derived(s.nestW ? hero(s.w, s.h, { r: 46, notch, nest }) : '');
  const shelf = $derived(s.nestW ? hero(s.w, s.h, { r: 46, nest }, s.shelfY) : '');
</script>

<div class="base" bind:clientWidth={w} bind:clientHeight={h} aria-hidden="true">
  {#if outer}<svg class="halo" width={s.w} height={s.h}>
      <path d={outer} fill="none" stroke="var(--ring-soft)" stroke-width="13" />
    </svg>
    <div class="satin" style:clip-path={`path('${outer}')`}>
      <Fall class="haze" y={s.shelfY - 240} />
    </div>{/if}
</div>
<div class="over" aria-hidden="true">
  {#if shelf}<div class="shelf" style:clip-path={`path('${shelf}')`}>
      <div class="cloth" style:transform="translateY({s.shelfY}px)"></div>
      <Fall class="cast" y={s.shelfY} />
    </div>
    <svg class="halo" width={s.w} height={s.h}>
      <linearGradient id="rim" gradientUnits="userSpaceOnUse" x1="0" x2="0" y1={s.shelfY} y2={s.shelfY + 90}>
        <stop offset="0" stop-color="var(--rim)" /><stop offset="1" stop-color="var(--shelf-edge)" />
      </linearGradient>
      <path d={shelf} fill="none" stroke="url(#rim)" stroke-width="1.5" />
    </svg>{/if}
</div>
<div class="chrome">
  {#if search}<Search /><Tour />{/if}
</div>

<style>
  /* Display type grows with the stage, so a large window does not leave the headline lost. */
  :global(.main .say h1),
  :global(.main .statement) {
    font-size: clamp(var(--t-display), 3.3cqi, 3.75rem);
  }
  :global(.main .content .say) {
    width: min(calc(100% - 330px), max(440px, 40cqi));
  }
  :global(.main .say p) {
    font-size: clamp(var(--t-body), 0.95cqi, 1rem);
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
  .shelf {
    position: absolute;
    inset: 0;
    background: var(--shelf);
  }
  /* After dark the shelf is brushed light, brightest along its rim, and it glows onto the wall behind. */
  .cloth {
    display: none;
    position: absolute;
    left: 0;
    right: 0;
    height: max(560px, 47.5cqi);
    /* a shade just under the rim, where the figures stand, so their labels read on any fold */
    background:
      linear-gradient(
        180deg,
        transparent 6px,
        rgba(8, 38, 72, 0.46) 26px,
        rgba(8, 38, 72, 0.42) 74px,
        transparent 150px
      ),
      url('../design/silk-deep.webp') 50% 0 / cover;
  }
  :global([data-theme='dark']) .cloth {
    display: block;
  }
  .shelf :global(.cast) {
    left: 0;
    right: 0;
    height: 150px;
    background:
      radial-gradient(22% 90% at 27% 0%, color-mix(in srgb, var(--glow-1) 80%, transparent), transparent 100%),
      radial-gradient(22% 100% at 49% 0%, color-mix(in srgb, var(--glow-2) 72%, transparent), transparent 100%),
      radial-gradient(26% 100% at 76% 0%, color-mix(in srgb, var(--glow-3) 75%, transparent), transparent 100%);
  }
  /* On the cloth, only the colour of the light: its own light and dark show through unchanged. The low
     folds keep their blue, so every category sits in the same night. */
  :global([data-theme='dark']) .shelf :global(.cast) {
    height: max(560px, 47.5cqi);
    mix-blend-mode: color;
    background: linear-gradient(172deg, var(--lit-1) 3%, var(--lit-2) 26%, var(--lit-3) 48%, transparent 76%);
  }
  .satin :global(.haze) {
    left: 0;
    right: 0;
    top: 0;
    height: 300px;
    background:
      radial-gradient(
        58% 80% at 70% 80%,
        var(--haze-1),
        color-mix(in srgb, var(--haze-1) 42%, transparent) 46%,
        transparent 100%
      ),
      radial-gradient(70% 50% at 20% 80%, var(--haze-2), transparent 100%);
  }
</style>
