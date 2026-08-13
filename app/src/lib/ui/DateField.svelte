<script lang="ts">
  // A date field that says when it is empty. WebKit draws today's date in an empty one, which
  // reads as a date somebody chose.
  import type { HTMLInputAttributes } from 'svelte/elements';
  let {
    value = $bindable(''),
    hint = 'Choose a date',
    bare = false,
    ...rest
  }: { value?: string; hint?: string; bare?: boolean } & Omit<HTMLInputAttributes, 'type' | 'value'> = $props();
</script>

<span class={['date', !value && 'blank']}>
  <input {...rest} class={[!bare && 'field']} type="date" bind:value />
  {#if !value}<span class="hint" aria-hidden="true">{hint}</span>{/if}
</span>

<style>
  .date {
    position: relative;
    display: block;
    min-width: 0;
  }
  input {
    width: 100%;
  }
  .hint {
    position: absolute;
    inset: 0 auto 0 14px;
    display: flex;
    align-items: center;
    color: var(--ink-3);
    font-size: var(--t-label);
    pointer-events: none;
  }
  .blank input::-webkit-datetime-edit {
    opacity: 0;
  }
  /* Once the owner is in the field, its own day, month and year parts take over. */
  .blank:focus-within input::-webkit-datetime-edit {
    opacity: 1;
  }
  .blank:focus-within .hint {
    display: none;
  }
</style>
