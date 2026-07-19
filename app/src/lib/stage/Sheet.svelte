<script lang="ts">
  import { onMount, tick } from 'svelte';
  import type { Layer } from './layers.svelte';
  import { closeLayer, dropLayer, layers } from './layers.svelte';
  import { reduced } from '../design/motion';
  import Orb from '../ui/Orb.svelte';
  let { layer, depth = 0 }: { layer: Layer; depth?: number } = $props();
  let host: HTMLElement, sheet: HTMLElement, body: HTMLElement, ghost: HTMLElement, skin: HTMLElement;
  let anims: Animation[] = [],
    settled = $state(false);
  const View = $derived(layer.component);
  onMount(() => {
    const src = layer.from,
      S = sheet.getBoundingClientRect(),
      calm = reduced();
    const opt = { duration: calm ? 160 : 560, easing: 'cubic-bezier(.52,0,.08,1)', fill: 'both' as const };
    if (src && !calm) {
      const r = src.getBoundingClientRect();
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
        zIndex: '0',
      });
      ghost.append(c);
      const x = r.left - S.left,
        y = r.top - S.top;
      ghost.style.width = r.width + 'px';
      ghost.style.height = r.height + 'px';
      const t = Math.max(0, y),
        l = Math.max(0, x),
        rt = Math.max(0, S.width - x - r.width),
        b = Math.max(0, S.height - y - r.height);
      // Nudge the whole surface so its opening window sits exactly on the source.
      const dx = x - l,
        dy = y - t,
        sw = S.width - l - rt,
        sh = S.height - t - b;
      // The skin carries the edge and the shadow, so the surface reads as an object while it travels.
      anims.push(
        skin.animate(
          [
            {
              transform: `translate(${l + dx}px,${t + dy}px)`,
              width: sw + 'px',
              height: sh + 'px',
              borderRadius: rad + 'px',
            },
            { transform: 'none', width: S.width + 'px', height: S.height + 'px', borderRadius: '46px' },
          ],
          opt,
        ),
      );
      anims.push(
        sheet.animate(
          [
            { clipPath: `inset(${t}px ${rt}px ${b}px ${l}px round ${rad}px)`, transform: `translate(${dx}px,${dy}px)` },
            { clipPath: 'inset(0 0 0 0 round 46px)', transform: 'none' },
          ],
          opt,
        ),
      );
      anims.push(
        ghost.animate(
          [
            { transform: `translate(${l}px,${t}px)`, opacity: 1 },
            { opacity: 1, offset: 0.16 },
            { opacity: 0, offset: 0.5 },
            { transform: `translate(${l * 0.5}px,${t * 0.35}px)`, opacity: 0 },
          ],
          opt,
        ),
      );
      anims.push(
        body.animate(
          [
            { opacity: 0, transform: 'translateY(14px)' },
            { opacity: 0, transform: 'translateY(10px)', offset: 0.3 },
            { opacity: 1, transform: 'none' },
          ],
          opt,
        ),
      );
      src.style.visibility = 'hidden';
    } else {
      anims.push(sheet.animate([{ opacity: 0 }, { opacity: 1 }], opt));
      anims.push(skin.animate([{ opacity: 0 }, { opacity: 1 }], opt));
    }
    // Once open, drop the effects: a finished clip-path would still mask every scroll frame.
    void Promise.all(anims.map((a) => a.finished))
      .then(() => {
        if (layer.closing) return;
        settled = true;
        for (const a of anims) a.cancel();
      })
      .catch(() => {});
    sheet.focus({ preventScroll: true });
    return () => {
      if (src) src.style.visibility = '';
    };
  });
  $effect(() => {
    if (!layer.closing) return;
    settled = false;
    for (const a of anims) {
      a.updatePlaybackRate(-1.35);
      a.play();
    }
    Promise.all(anims.map((a) => a.finished))
      .catch(() => {})
      .then(async () => {
        const from = layer.from;
        if (from) from.style.visibility = '';
        dropLayer(layer.id);
        // The deck is inert while a sheet is open, so focus can only return once it is live again.
        await tick();
        layer.back?.focus({ preventScroll: true });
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

<div class="host" bind:this={host} style:--d={depth}>
  <button class="veil" tabindex="-1" aria-label="Close" onclick={() => closeLayer(layer.id)}></button>
  <div class="shade"><div class="skin" bind:this={skin}></div></div>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div
    class={['sheet', settled && 'settled']}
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
  .sheet,
  .shade {
    position: absolute;
    inset: calc(26px + var(--d) * 12px) calc(30px + var(--d) * 10px) calc(26px - var(--d) * 4px)
      calc(var(--rail) + 62px + var(--d) * 22px);
    border-radius: 46px;
  }
  .sheet {
    overflow: hidden;
    outline: none;
    will-change: clip-path, transform;
    clip-path: inset(0 round 46px);
  }
  .settled {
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
  .body {
    height: 100%;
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
