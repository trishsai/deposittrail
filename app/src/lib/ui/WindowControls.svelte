<script lang="ts">
  // Minimise, maximise and close for Windows, where the app draws its own title strip.
  import { getCurrentWindow } from '@tauri-apps/api/window';
  const win = getCurrentWindow();
  let max = $state(false);
  $effect(() => {
    let off: (() => void) | undefined,
      gone = false;
    const read = () => void win.isMaximized().then((m) => (max = m));
    read();
    void win.onResized(read).then((u) => (gone ? u() : (off = u)));
    return () => {
      gone = true;
      off?.();
    };
  });
</script>

<div class="controls">
  <button aria-label="Minimise" title="Minimise" onclick={() => win.minimize()}>
    <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0 5h10" /></svg>
  </button>
  <button
    aria-label={max ? 'Restore' : 'Maximise'}
    title={max ? 'Restore' : 'Maximise'}
    onclick={() => win.toggleMaximize()}
  >
    <svg viewBox="0 0 10 10" aria-hidden="true">
      {#if max}<path d="M.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2" />{:else}<path d="M.5.5h9v9h-9z" />{/if}
    </svg>
  </button>
  <button class="close" aria-label="Close" title="Close" onclick={() => win.close()}>
    <svg viewBox="0 0 10 10" aria-hidden="true"><path d="m0 0 10 10M10 0 0 10" /></svg>
  </button>
</div>

<style>
  .controls {
    position: absolute;
    top: 0;
    right: 0;
    display: flex;
    z-index: 50;
  }
  button {
    width: 46px;
    height: 34px;
    display: grid;
    place-items: center;
    color: var(--ink);
  }
  button:hover {
    background: color-mix(in srgb, var(--ink) 9%, transparent);
  }
  .close:hover {
    background: #c42b1c;
    color: #fff;
  }
  button:focus-visible {
    outline-offset: -3px;
  }
  svg {
    width: 10px;
    height: 10px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1;
  }
</style>
