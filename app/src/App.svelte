<script lang="ts">
  import Sheet from './lib/stage/Sheet.svelte';
  import Stage from './lib/stage/Stage.svelte';
  import { stage } from './lib/stage/geometry.svelte';
  import { layers } from './lib/stage/layers.svelte';
  import { current, goto, nav, warm } from './lib/stage/navigate.svelte';
  import { app, boot } from './lib/state/app.svelte';
  import { isTauri } from './lib/api/client';
  import Tour from './lib/tour/Tour.svelte';
  import WindowControls from './lib/ui/WindowControls.svelte';
  import Rail from './lib/ui/Rail.svelte';
  import Toast from './lib/ui/Toast.svelte';
  import DropTarget from './lib/files/DropTarget.svelte';
  import Welcome from './sections/welcome/Welcome.svelte';

  const receded = $derived(layers.list.some((l) => !l.closing));
  const Section = $derived(current.view);
  // macOS draws its traffic lights inside our strip; Windows gets the app's own controls there.
  const windows = isTauri && navigator.userAgent.includes('Windows');
  const mac = isTauri && navigator.userAgent.includes('Mac');
  void boot();
  $effect(() => {
    if (app.phase === 'ready' && !nav.id) void goto('home');
  });
</script>

<div
  class="win"
  style:--cat={stage.tint ?? 'transparent'}
  style:--strip-left={mac ? '92px' : undefined}
  style:--strip-right={windows ? '150px' : undefined}
>
  <div class="drag" data-tauri-drag-region></div>
  {#if windows}<WindowControls />{/if}
  {#if app.phase === 'ready'}<Tour />{/if}
  <div class="frame">
    {#if app.phase === 'ready'}
      <div class={['deck', receded && 'back']} inert={layers.list.length > 0}>
        <Rail active={nav.id || 'home'} business={app.business?.name} onselect={goto} onwarm={warm} />
        <div class="room">
          <main class="main">
            <Stage />{#key nav.id}{#if Section}<Section />{/if}{/key}
          </main>
        </div>
      </div>
      {#each layers.list as l, i (l.id)}<Sheet layer={l} depth={i} />{/each}
    {:else if app.phase !== 'loading'}<Welcome />{/if}
  </div>
  <DropTarget />
  <Toast />
</div>

<style>
  .win {
    height: 100%;
    padding: 34px 14px 14px;
    position: relative;
  }
  .drag {
    position: absolute;
    inset: 0 0 auto;
    height: 34px;
  }
  .frame {
    position: relative;
    height: 100%;
    border-radius: var(--r-frame);
    background: var(--frame);
    box-shadow:
      var(--sh-frame),
      inset 0 0 0 1.5px var(--ring);
  }
  .deck {
    position: absolute;
    inset: 0;
    padding: 18px 14px 14px 20px;
    display: grid;
    grid-template-columns: var(--rail) minmax(0, 1fr);
    gap: 18px;
    transform-origin: 50% 46%;
    transition:
      transform var(--d-open) var(--drawer),
      opacity var(--d-open) ease;
  }
  .deck.back {
    transform: scale(0.972);
    opacity: 0.38;
  }
  .room {
    container: room/size;
    min-width: 0;
    min-height: 0;
  }
  .main {
    height: 100%;
    display: grid;
    min-width: 0;
    min-height: 0;
    grid-template: 'hero aside' minmax(0, 1fr) / minmax(0, 1fr) clamp(380px, 32.5cqw, 470px);
    column-gap: 16px;
  }
  /* Small windows: the stage takes the full width and the right column becomes a second scene below it. */
  @container room (max-width:1090px) {
    .main {
      grid-template: 'hero' 780px 'aside' auto / minmax(0, 1fr);
      row-gap: 18px;
      overflow-y: auto;
      overscroll-behavior: contain;
      border-radius: 52px;
      scrollbar-width: none;
    }
  }
  @container room (min-width:1090.1px) and (max-height:700px) {
    .main {
      grid-template-rows: 700px;
      overflow-y: auto;
      border-radius: 52px;
      scrollbar-width: none;
    }
  }
</style>
