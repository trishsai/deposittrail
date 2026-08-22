<script lang="ts">
  // The line under a form that says what to change. Pair it with aria-invalid on the field itself.
  let { text = '' }: { text?: string | false | null } = $props();
</script>

<div class="slot" role="status">
  {#if text}<p>{text}</p>{/if}
</div>

<style>
  p {
    padding-top: 4px;
    color: var(--st-late);
    font-size: var(--t-label);
    line-height: 1.35;
    transition: opacity 140ms ease;
    @starting-style {
      opacity: 0;
    }
  }
</style>
