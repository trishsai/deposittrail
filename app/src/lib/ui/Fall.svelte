<script lang="ts">
  // A large area the category's light falls on. Repainting a gradient this size on every frame drops
  // frames, so each light is its own layer and one fades in as the last fades out. The parent paints it.
  import { cubicInOut } from 'svelte/easing';
  import { fade } from 'svelte/transition';
  import { lightOf } from '../design/light';
  import { theme } from '../design/theme.svelte';
  import { stage } from '../stage/geometry.svelte';
  let { class: cls, y = 0 }: { class: string; y?: number } = $props();
  // The theme decides which value a category token has, so the light is worked out again with it.
  const light = $derived((theme.dark, lightOf(stage.tint)));
  const over = { duration: 620, easing: cubicInOut };
</script>

{#key light}<div
    class={['fall', cls]}
    style={light}
    data-lit={light ? '' : undefined}
    style:transform={y ? `translateY(${y}px)` : undefined}
    in:fade={over}
    out:fade={over}
  ></div>{/key}

<style>
  .fall {
    position: absolute;
    pointer-events: none;
  }
</style>
