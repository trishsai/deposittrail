<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import type { Layer, SheetShape } from './layers.svelte';
  import { closeLayer, defaultShape, dropLayer, hostShape, layers } from './layers.svelte';
  import { reduced } from '../design/motion';
  import Orb from '../ui/Orb.svelte';
  let { layer, depth = 0 }: { layer: Layer; depth?: number } = $props();
  let host: HTMLElement, box: HTMLElement, sheet: HTMLElement, body: HTMLElement, ghost: HTMLElement, skin: HTMLElement;
  let anims: Animation[] = [],
    settled = $state(false),
    placed = $state(false);
  const View = $derived(layer.component);

  // The view reports its shape as it initialises, before this component mounts.
  let shape: SheetShape = defaultShape;
  hostShape((s) => {
    const first = shape === defaultShape;
    const same = s.size === shape.size && s.fill === shape.fill;
    shape = s;
    if (!first && !same && placed) untrack(() => void tick().then(() => place()));
  });

  const WIDE = { small: 520, medium: 760 };
  const EDGE = 26;
  /** Where the sheet grew from, measured once, before the deck behind starts to recede. */
  let origin: DOMRect | null = null,
    hostBox: DOMRect,
    tallest = 0;
  // In the class list below, or Svelte's next class write would drop it.
  let hugging = $state(false);
  /** The height on screen when a grown sheet eases to its new one. */
  let previous = '';
  const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));

  /** Puts the box in its final place. Content that arrives later may grow it, never shrink it. */
  function place(afresh = false) {
    if (!box) return;
    const W = host.clientWidth,
      H = host.clientHeight,
      rail = parseFloat(getComputedStyle(host).getPropertyValue('--rail')) || 84;
    const size = shape.size === 'medium' && innerWidth < 1060 ? 'large' : shape.size;
    const large = size === 'large';
    const fill = large && shape.fill;
    let width: number, left: number, top: number, max: number;
    if (large) {
      // Past the rail and over the whole stage, so no sliver of its curve shows beside the sheet.
      left = rail + 40 + depth * 22;
      width = W - left - 30 - depth * 10;
      top = EDGE + depth * 12;
      max = H - top - (EDGE - depth * 4);
    } else {
      width = Math.min(WIDE[size], W - EDGE * 2);
      max = H - EDGE * 2;
      left = origin ? origin.left - hostBox.left + origin.width / 2 - width / 2 : (W - width) / 2;
      // Beside the rail when there is room, so the sections stay in reach of the eye.
      left = clamp(left, Math.min(rail + 40, W - EDGE - width), W - EDGE - width);
      top = EDGE;
    }
    if (afresh || width !== box.offsetWidth) tallest = 0;
    hugging = !fill;
    box.style.width = width + 'px';
    box.style.left = left + 'px';
    box.style.setProperty('--sheet-max', max + 'px');
    box.style.setProperty('--sheet-min', Math.min(tallest, max) + 'px');
    box.classList.toggle('hug', !fill); // now, before measuring
    let height = max;
    if (!fill) {
      box.style.height = 'auto';
      const natural = Math.min(max, Math.max(tallest, body.offsetHeight));
      box.style.height = previous || natural + 'px';
      height = tallest = natural;
      box.style.setProperty('--sheet-min', height + 'px');
    }
    if (large) {
      if (!fill) top = Math.max(top, (H - height) / 2);
    } else {
      const centre = origin ? origin.top - hostBox.top + origin.height / 2 : H / 2;
      top = clamp(centre - height / 2, EDGE, H - EDGE - height);
    }
    if (previous) void box.offsetHeight; // start the ease from the height on screen
    box.style.top = top + 'px';
    box.style.height = height + 'px';
    previous = '';
  }
  function regrow() {
    if (!hugging || !settled || layer.closing) return;
    const h = body.offsetHeight;
    if (h <= tallest + 1) return;
    previous = box.style.height;
    place();
  }

  /** The travel between the source and the box as it stands now. */
  function motion(calm: boolean) {
    const opt = { duration: calm ? 160 : 560, easing: 'cubic-bezier(.52,0,.08,1)', fill: 'both' as const };
    const src = layer.from;
    ghost.replaceChildren();
    if (!origin || !src || calm) {
      return [
        sheet.animate([{ opacity: 0 }, { opacity: 1 }], opt),
        skin.animate([{ opacity: 0 }, { opacity: 1 }], opt),
      ];
    }
    const S = box.getBoundingClientRect(),
      r = origin;
    const rad = Math.min(parseFloat(getComputedStyle(src).borderTopLeftRadius) || 28, r.height / 2);
    const c = src.cloneNode(true) as HTMLElement;
    c.removeAttribute('id');
    Object.assign(c.style, {
      position: 'absolute',
      inset: 'auto',
      left: '0',
      top: '0',
      width: r.width + 'px',
      height: r.height + 'px',
      margin: '0',
      transform: 'none',
      visibility: 'visible',
      zIndex: '0',
    });
    ghost.append(c);
    const x = r.left - S.left,
      y = r.top - S.top;
    ghost.style.width = r.width + 'px';
    ghost.style.height = r.height + 'px';
    // The opening window inside the sheet, then a nudge so it sits exactly on the source.
    const sw = Math.min(r.width, S.width),
      sh = Math.min(r.height, S.height);
    const l = clamp(x, 0, S.width - sw),
      t = clamp(y, 0, S.height - sh);
    const dx = x - l,
      dy = y - t;
    return [
      // The skin carries the edge and the shadow, so the surface reads as an object while it travels.
      skin.animate(
        [
          {
            transform: `translate(${x}px,${y}px)`,
            width: sw + 'px',
            height: sh + 'px',
            borderRadius: rad + 'px',
          },
          { transform: 'none', width: S.width + 'px', height: S.height + 'px', borderRadius: '46px' },
        ],
        opt,
      ),
      sheet.animate(
        [
          {
            clipPath: `inset(${t}px ${S.width - l - sw}px ${S.height - t - sh}px ${l}px round ${rad}px)`,
            transform: `translate(${dx}px,${dy}px)`,
          },
          { clipPath: 'inset(0px 0px 0px 0px round 46px)', transform: 'none' },
        ],
        opt,
      ),
      ghost.animate(
        [
          { transform: `translate(${l}px,${t}px)`, opacity: 1 },
          { opacity: 1, offset: 0.16 },
          { opacity: 0, offset: 0.5 },
          { transform: `translate(${l * 0.5}px,${t * 0.35}px)`, opacity: 0 },
        ],
        opt,
      ),
      body.animate(
        [
          { opacity: 0, transform: 'translateY(14px)' },
          { opacity: 0, transform: 'translateY(10px)', offset: 0.3 },
          { opacity: 1, transform: 'none' },
        ],
        opt,
      ),
    ];
  }

  function settle() {
    const run = anims;
    // Once open, drop the effects: a finished clip-path would still mask every scroll frame.
    void Promise.all(run.map((a) => a.finished))
      .then(() => {
        if (layer.closing) return;
        settled = true;
        for (const a of run) a.cancel();
        requestAnimationFrame(regrow);
      })
      .catch(() => {});
  }

  onMount(() => {
    const src = layer.from;
    hostBox = host.getBoundingClientRect();
    origin = src?.isConnected ? src.getBoundingClientRect() : null;
    sheet.focus({ preventScroll: true });
    const began = performance.now();
    let frame = 0;
    // Wait a moment for the first figures, so the sheet opens at the size it will keep.
    const start = () => {
      if (layer.closing) return;
      if (!shape.ready && performance.now() - began < 240) return void (frame = requestAnimationFrame(start));
      place(true);
      placed = true;
      anims = motion(reduced());
      if (src && !reduced()) src.style.visibility = 'hidden';
      settle();
    };
    void tick().then(start);
    // A frame later: resizing the box inside the callback would loop the observer.
    const seen = new ResizeObserver(() => requestAnimationFrame(regrow));
    seen.observe(body);
    const resized = () => {
      if (!placed) return;
      hostBox = host.getBoundingClientRect();
      place(true);
    };
    addEventListener('resize', resized);
    return () => {
      cancelAnimationFrame(frame);
      seen.disconnect();
      removeEventListener('resize', resized);
      if (src) src.style.visibility = '';
    };
  });

  async function gone() {
    const from = layer.from;
    if (from) from.style.visibility = '';
    dropLayer(layer.id);
    // The deck is inert while a sheet is open, so focus can only return once it is live again.
    await tick();
    layer.back?.focus({ preventScroll: true });
  }
  $effect(() => {
    if (!layer.closing) return;
    untrack(() => {
      if (!placed) return void gone();
      if (settled) {
        // The box may have grown or the window changed since it opened: travel back from where it is.
        anims = motion(reduced());
        for (const a of anims) a.currentTime = Number(a.effect!.getTiming().duration);
      }
      settled = false;
      for (const a of anims) {
        a.updatePlaybackRate(-1.35);
        a.play();
      }
      void Promise.all(anims.map((a) => a.finished))
        .catch(() => {})
        .then(gone);
    });
  });
  const escape = (e: KeyboardEvent) => {
    if (e.key !== 'Escape') return;
    e.stopPropagation();
    closeLayer(layer.id);
  };
  // A button that removes itself (or an expired notice) drops focus to the page; Escape still folds the top sheet.
  const orphaned = (e: KeyboardEvent) => {
    if (document.activeElement !== document.body) return;
    if ([...layers.list].reverse().find((l) => !l.closing)?.id === layer.id) escape(e);
  };
</script>

<svelte:window onkeydown={orphaned} />

<div class="host" bind:this={host}>
  <button class="veil" tabindex="-1" aria-label="Close" onclick={() => closeLayer(layer.id)}></button>
  <div class={['sheetbox', !placed && 'waiting', settled && 'settled', hugging && 'hug']} bind:this={box}>
    <div class="skin" bind:this={skin}></div>
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div
      class="sheet"
      bind:this={sheet}
      role="dialog"
      aria-modal="true"
      aria-label={layer.label}
      tabindex="-1"
      onkeydown={escape}
    >
      <div class="ghost" bind:this={ghost} aria-hidden="true" inert></div>
      <div class="body" bind:this={body}><View {...layer.props} close={() => closeLayer(layer.id)} /></div>
      <div class="x"><Orb icon="x" size={44} label="Close" onclick={() => closeLayer(layer.id)} /></div>
    </div>
  </div>
</div>

<style>
  .host {
    position: absolute;
    inset: 0;
    z-index: 20;
  }
  .veil {
    position: absolute;
    inset: 0;
    border-radius: var(--r-frame);
  }
  .sheetbox {
    position: absolute;
    left: 0;
    top: 0;
  }
  .waiting {
    opacity: 0;
  }
  .settled {
    transition:
      height 200ms ease,
      top 200ms ease;
  }
  .sheet {
    position: relative;
    height: 100%;
    overflow: hidden;
    outline: none;
    border-radius: 46px;
    will-change: clip-path, transform;
    clip-path: inset(0 round 46px);
  }
  .settled .sheet {
    clip-path: none;
    will-change: auto;
  }
  .settled .ghost {
    display: none;
  }
  .skin {
    position: absolute;
    left: 0;
    top: 0;
    width: 100%;
    height: 100%;
    border-radius: 46px;
    background: var(--sheet);
    box-shadow: var(--sh-sheet);
    contain: layout style;
    will-change: transform, width, height;
  }
  .settled .skin {
    will-change: auto;
  }
  .body {
    height: 100%;
  }
  /* Hugging: the view takes its natural height, up to the room there is. */
  .sheetbox:global(.hug) .body {
    height: auto;
  }
  .ghost {
    position: absolute;
    left: 0;
    top: 0;
    z-index: 2;
    pointer-events: none;
  }
  .x {
    position: absolute;
    right: 18px;
    top: 18px;
    z-index: 5;
  }
</style>
