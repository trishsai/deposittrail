<script lang="ts">
  // Our file control: "Choose a file", then its name with a way to remove it. A file can be dropped on it.
  import { isTauri, pickFiles } from '../api/client';
  import Button from './Button.svelte';
  import Orb from './Orb.svelte';
  let {
    accept = '',
    busy = false,
    action,
    onfile,
    onpath,
  }: {
    accept?: string;
    busy?: boolean;
    /** What the second button does with the chosen file. */
    action: string;
    onfile: (file: File) => void;
    /** In the desktop app the system dialog gives a path instead of the file. */
    onpath: (path: string) => void;
  } = $props();
  let input: HTMLInputElement | undefined = $state(),
    file = $state.raw<File | null>(null),
    path = $state(''),
    over = $state(false);
  const name = $derived(file?.name ?? path.split(/[\\/]/).pop() ?? '');
  async function choose() {
    if (!isTauri) return input?.click();
    const [p] = await pickFiles(false);
    if (p) {
      path = p;
      file = null;
    }
  }
  function drop(e: DragEvent) {
    const dropped = e.dataTransfer?.files[0];
    if (!dropped) return;
    // The window's own drop target would start an import.
    e.preventDefault();
    e.stopPropagation();
    over = false;
    file = dropped;
    path = '';
  }
  const hold = (e: DragEvent) => {
    if (!e.dataTransfer?.types.includes('Files')) return;
    e.preventDefault();
    e.stopPropagation();
    over = true;
  };
  const clear = () => {
    file = null;
    path = '';
  };
</script>

<div
  class={['pick', over && 'over']}
  role="group"
  aria-label="File"
  ondragenter={hold}
  ondragover={hold}
  ondragleave={() => (over = false)}
  ondrop={drop}
>
  <input
    bind:this={input}
    type="file"
    {accept}
    hidden
    onchange={(e) => {
      file = e.currentTarget.files?.[0] ?? null;
      e.currentTarget.value = '';
    }}
  />
  {#if name}
    <span class="name">{name}</span>
    <Orb icon="x" size={32} tone="flat" label="Remove {name}" onclick={clear} />
    <Button size="s" tone="dark" {busy} onclick={() => (file ? onfile(file) : onpath(path))}>{action}</Button>
  {:else}
    <Button size="s" {busy} onclick={choose}>Choose a file</Button>
    <span class="hint">or drop it here</span>
  {/if}
</div>

<style>
  .pick {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    padding: 10px;
    border: 1.5px dashed var(--ink-faint);
    border-radius: 26px;
  }
  .over {
    background: var(--pearl);
    border-color: var(--ink);
  }
  .name {
    flex: 1;
    min-width: 0;
    padding-left: 8px;
    font-weight: 560;
    overflow-wrap: anywhere;
  }
  .hint {
    color: var(--ink-3);
    font-size: var(--t-label);
  }
</style>
