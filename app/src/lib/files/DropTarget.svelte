<script lang="ts">
  // Listens for files dropped anywhere in the window and shows where they will go.
  import { onMount } from 'svelte';
  import { fade } from 'svelte/transition';
  import { isTauri } from '../api/client';
  import { reduced } from '../design/motion';
  import { app } from '../state/app.svelte';
  import { problem, say } from '../state/toast.svelte';
  import Icon from '../ui/Icon.svelte';
  import { fileSource } from './queue.svelte';
  import { take } from './intake.svelte';

  let over = $state(0),
    count = $state(0);
  const accepted = () => {
    over = 0;
    if (app.phase === 'ready') return true;
    say('Create or open a business first, then drop the file again.');
    return false;
  };

  onMount(() => {
    if (isTauri) {
      let stop: (() => void) | undefined,
        gone = false;
      void import('@tauri-apps/api/webview')
        .then(({ getCurrentWebview }) =>
          getCurrentWebview().onDragDropEvent(({ payload }) => {
            if (payload.type === 'enter') {
              count = payload.paths.length;
              over = 1;
            } else if (payload.type === 'leave') over = 0;
            else if (payload.type === 'drop' && accepted())
              void take(payload.paths.map((path) => ({ kind: 'path', path })));
          }),
        )
        .then((off) => (gone ? off() : (stop = off)))
        .catch(problem);
      return () => {
        gone = true;
        stop?.();
      };
    }
    // In a browser (development) the page receives the files themselves.
    const files = (e: DragEvent) => e.dataTransfer?.types.includes('Files') ?? false;
    const enter = (e: DragEvent) => {
      if (!files(e)) return;
      e.preventDefault();
      count = e.dataTransfer?.items.length ?? 0;
      over++;
    };
    const move = (e: DragEvent) => files(e) && e.preventDefault();
    const leave = (e: DragEvent) => files(e) && (over = Math.max(0, over - 1));
    const drop = (e: DragEvent) => {
      if (!files(e)) return;
      e.preventDefault();
      const list = [...(e.dataTransfer?.files ?? [])];
      if (accepted()) void Promise.all(list.map(fileSource)).then((s) => take(s), problem);
    };
    const events = { dragenter: enter, dragover: move, dragleave: leave, drop } as const;
    for (const [name, fn] of Object.entries(events)) addEventListener(name, fn as EventListener);
    return () => {
      for (const [name, fn] of Object.entries(events)) removeEventListener(name, fn as EventListener);
    };
  });
</script>

{#if over}
  <div class="drop" transition:fade={{ duration: reduced() ? 0 : 140 }} role="status">
    <div class="tray">
      <span class="med m-metal"><Icon name="records" size={30} w={1.6} /></span>
      <h2>Drop to import</h2>
      <p>
        {count === 1 ? 'One file' : count ? `${count} files` : 'Your files'} will open in the guided import. Nothing is saved
        until you say so.
      </p>
    </div>
  </div>
{/if}

<style>
  .drop {
    position: fixed;
    inset: 34px 14px 14px;
    z-index: 80;
    border-radius: var(--r-frame);
    background: var(--scrim);
    display: grid;
    place-items: center;
    padding: 24px;
    pointer-events: none;
  }
  .tray {
    width: min(440px, 100%);
    padding: 40px 36px 34px;
    border-radius: var(--r-panel);
    background: var(--sheet);
    box-shadow: var(--sh-sheet);
    outline: 1.5px dashed var(--ink-faint);
    outline-offset: -14px;
    text-align: center;
    display: grid;
    justify-items: center;
    gap: 10px;
  }
  .med {
    width: 72px;
    height: 72px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    color: var(--on-mat);
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.9);
  }
  h2 {
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.025em;
  }
  p {
    color: var(--ink-2);
    text-wrap: balance;
  }
</style>
