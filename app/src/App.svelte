<script lang="ts">
  import Sheet from './lib/stage/Sheet.svelte';
  import Stage from './lib/stage/Stage.svelte';
  import { stage } from './lib/stage/geometry.svelte';
  import { layers } from './lib/stage/layers.svelte';
  import { lightOf } from './lib/design/light';
  import { theme } from './lib/design/theme.svelte';
  import { current, goto, nav, warm } from './lib/stage/navigate.svelte';
  import { app, boot } from './lib/state/app.svelte';
  import { isTauri } from './lib/api/client';
  import WindowControls from './lib/ui/WindowControls.svelte';
  import Rail from './lib/ui/Rail.svelte';
  import Toast from './lib/ui/Toast.svelte';
  import DropTarget from './lib/files/DropTarget.svelte';
  import Welcome from './sections/welcome/Welcome.svelte';

  const receded = $derived(layers.list.some((l) => !l.closing));
  const Section = $derived(current.view);
  // The theme decides which value a category token has, so the light is worked out again with it.
  const light = $derived((theme.dark, lightOf(stage.tint)));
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
  style={light}
  data-lit={stage.tint ? '' : undefined}
  style:--strip-left={mac ? '92px' : undefined}
  style:--strip-right={windows ? '150px' : undefined}
>
  <div class="drag" data-tauri-drag-region></div>
  {#if windows}<WindowControls />{/if}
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
    {:else if app.phase !== 'loading'}
      <div class={['first', receded && 'back']} inert={layers.list.length > 0}><Welcome /></div>
    {/if}
    {#each layers.list as l, i (l.id)}<Sheet layer={l} depth={i} />{/each}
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
    padding: 16px 12px 12px 17px;
    display: grid;
    grid-template-columns: var(--rail) minmax(0, 1fr);
    gap: 18px;
  }
  .deck,
  .first {
    position: absolute;
    inset: 0;
    transform-origin: 50% 46%;
    transition:
      transform var(--d-open) var(--drawer),
      opacity var(--d-open) ease;
  }
  .back {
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
    grid-template: 'hero aside' minmax(0, 1fr) / minmax(0, 1fr) clamp(348px, 30.5cqw, 440px);
    column-gap: 16px;
  }
  /* Small windows: the stage takes the full width and the right column becomes a second scene below it. */
  @container room (max-width:1090px) {
    .main {
      grid-template: 'hero' 780px 'aside' max-content / minmax(0, 1fr);
      row-gap: 18px;
      margin: -9px;
      padding: 9px;
      height: calc(100% + 18px);
      overflow-y: auto;
      overscroll-behavior: contain;
      border-radius: 55px;
      scrollbar-width: none;
    }
  }
  @container room (min-width:1090.1px) and (max-height:700px) {
    .main {
      grid-template-rows: 700px;
      margin: -9px;
      padding: 9px;
      height: calc(100% + 18px);
      overflow-y: auto;
      border-radius: 55px;
      scrollbar-width: none;
    }
  }
</style>
