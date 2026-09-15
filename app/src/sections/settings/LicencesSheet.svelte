<script lang="ts">
  // The full licence text of everything shipped in the app, as the installers carry it.
  import { count } from '../../lib/format';
  import { query } from '../../lib/state/query.svelte';
  import SheetFrame from '../../lib/ui/SheetFrame.svelte';
  const text = query('licences_text', () => ({}));
  // Each block of the file is a ruled heading with the names that use it, then the licence itself.
  const blocks = $derived.by(() => {
    const parts = (text.data ?? '').split(/^={20,}$/m).map((x) => x.trim());
    const found: { names: string[]; body: string }[] = [];
    for (let i = 1; i + 1 < parts.length; i += 2)
      found.push({
        names: parts[i]!.split('\n')
          .slice(1)
          .map((n) => n.trim()),
        body: parts[i + 1]!,
      });
    return found;
  });
</script>

<SheetFrame
  size="medium"
  ready={text.settled}
  fill
  title="Licence texts"
  sub={blocks.length
    ? `${count(blocks.length)} texts, each under the names that use it. SQLite is in the public domain.`
    : ''}
>
  {#if text.error}<p role="alert">{text.error.message}</p>{/if}
  {#each blocks as b, i (i)}
    <section>
      <h2>{b.names.join(', ')}</h2>
      <p>{b.body}</p>
    </section>
  {/each}
</SheetFrame>

<style>
  section {
    padding: 14px 10px;
    content-visibility: auto;
    contain-intrinsic-size: auto 480px;
  }
  section + section {
    box-shadow: inset 0 1px 0 var(--line);
  }
  h2 {
    font-size: var(--t-label);
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  p {
    margin-top: 8px;
    max-width: 78ch;
    color: var(--ink-2);
    font-size: var(--t-label);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
  }
</style>
