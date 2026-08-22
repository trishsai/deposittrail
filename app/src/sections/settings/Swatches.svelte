<script lang="ts">
  // The category palette as a radio group. Each swatch is named, so colour is never the only signal.
  import { catColor, palette } from '../../lib/design/category';
  let { label, value, pick }: { label: string; value: string; pick: (key: string) => void } = $props();
  let els: HTMLButtonElement[] = $state([]);
  const at = $derived(Math.max(0, palette.indexOf(value)));
  const key = (e: KeyboardEvent, n: number) => {
    const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    const to = (n + d + palette.length) % palette.length;
    els[to]?.focus();
    pick(palette[to]!);
  };
</script>

<div role="radiogroup" aria-label={label}>
  {#each palette as k, n (k)}
    <button
      type="button"
      role="radio"
      class="hov"
      aria-checked={k === value}
      aria-label={k}
      title={k[0]!.toUpperCase() + k.slice(1)}
      tabindex={n === at ? 0 : -1}
      bind:this={els[n]}
      onclick={() => pick(k)}
      onkeydown={(e) => key(e, n)}
    >
      <i style:background="var(--c-{k})"></i>
    </button>
  {/each}
</div>

<style>
  div {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
  }
  button {
    width: 34px;
    height: 34px;
    border-radius: 50%;
    display: grid;
    place-items: center;
  }
  i {
    width: 22px;
    height: 22px;
    border-radius: 50%;
  }
  [aria-checked='true'] {
    box-shadow: inset 0 0 0 2px var(--ink);
  }
</style>
