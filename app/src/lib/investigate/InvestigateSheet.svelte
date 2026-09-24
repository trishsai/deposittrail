<script lang="ts">
  // The investigator on its own surface, for questions that are not about one record.
  import type { RecordRef } from '../api/types';
  import SheetFrame from '../ui/SheetFrame.svelte';
  import Investigate from './Investigate.svelte';
  let { ref = null, question = '' }: { ref?: RecordRef | null; question?: string; close: () => void } = $props();
  const context = $derived(ref?.kind === 'investigation' ? null : ref);
  const earlier = $derived(ref?.kind === 'investigation' ? ref.id : null);
</script>

<SheetFrame
  size="medium"
  title="Ask about your records"
  sub="Every answer lists what was checked and links to the records it used."
>
  <div class="well tile ask"><Investigate {context} {earlier} first={question} /></div>
</SheetFrame>

<style>
  .ask {
    --answer: 1.3125rem;
  }
  /* The sheet's own title already says it. */
  .ask :global(h2) {
    display: none;
  }
</style>
