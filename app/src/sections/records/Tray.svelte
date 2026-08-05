<script lang="ts">
  // The focal object: a tray with the newest files standing in it as sheets, and the one empty
  // slot where the next file goes.
  import type { ImportBatch } from '../../lib/api/types';
  import { breakable, clip, kinds } from '../../lib/files/labels';
  import { count } from '../../lib/format';
  import Icon from '../../lib/ui/Icon.svelte';

  let {
    files,
    width,
    height,
    onopen,
    onadd,
  }: {
    files: ImportBatch[];
    width: number;
    height: number;
    onopen: (batch: ImportBatch, el: HTMLElement) => void;
    onadd: (el: HTMLElement) => void;
  } = $props();

  const skins = ['m-champagne', 'm-iris', 'm-tide', 'm-pearl'];
  // The statement ends near 250 px; sheets stand between it and the shelf.
  const tall = $derived(Math.max(120, Math.min(320, height - 270)));
  const wide = $derived(Math.max(112, Math.min(Math.max(158, width * 0.15), width * 0.19)));
  // Sheets never overlap: fewer of them stand when the room is narrow.
  const fit = $derived(Math.max(1, Math.min(5, Math.floor((width - 32 + 6) / (wide + 6)) - 1)));
  const short = $derived(tall < 140);
  const drop = $derived(short ? 0 : Math.max(0, Math.min(12, (tall - 140) / 3)));
  const sheets = $derived(files.slice(0, fit));
  const slots = $derived(sheets.length + 1);
  const step = $derived(wide + 6);
  const left = $derived((width - (step * (slots - 1) + wide)) / 2);

  const trouble = (b: ImportBatch) =>
    b.status === 'undone'
      ? { icon: 'back', text: 'Undone', tone: 'wait' }
      : b.counts.needs_review
        ? { icon: 'gap', text: `${count(b.counts.needs_review)} to review`, tone: 'unsure' }
        : b.counts.rejected
          ? { icon: 'x', text: `${count(b.counts.rejected)} rejected`, tone: 'late' }
          : { icon: 'check', text: `${count(b.counts.accepted)} in`, tone: 'ok' };
</script>

<div class="tray" style:height="{height}px">
  <button
    class="sheet slot"
    style:left="{left}px"
    style:width="{wide}px"
    style:height="{tall}px"
    onclick={(e) => onadd(e.currentTarget)}
  >
    <Icon name="plus" size={22} w={1.8} />
    <span>Drop a file here</span>
    <small>or choose one</small>
  </button>
  {#each sheets as b, i (b.batch_id)}
    {const t = $derived(trouble(b))}
    <button
      class="sheet {skins[i % skins.length]}"
      style:left="{left + (i + 1) * step}px"
      style:width="{wide}px"
      style:height="{tall - Math.min(i, 3) * drop}px"
      style:z-index={fit - i}
      onclick={(e) => onopen(b, e.currentTarget)}
      aria-label="{b.file_name}, {kinds[b.source_kind]}, {t.text}. Open its rows."
    >
      {#if !short}<span class="kind">{kinds[b.source_kind]}</span>{/if}
      <b>{breakable(clip(b.file_name.replace(/\.(csv|pdf|tsv|txt)$/i, ''), 26))}</b>
      <span class="state {t.tone}"><Icon name={t.icon} size={12} w={2.4} />{t.text}</span>
    </button>
  {/each}
</div>

<style>
  .tray {
    position: relative;
    pointer-events: none;
  }
  .sheet {
    position: absolute;
    bottom: -14px;
    pointer-events: auto;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    padding: 13px 12px 26px;
    border-radius: 24px 24px 0 0;
    box-shadow: var(--sh-card);
    color: #1d1c19;
    text-align: left;
    overflow: hidden;
    transition: transform var(--d-move) var(--arrive);
  }
  :global([data-theme='dark']) .sheet:not(.slot) {
    color: #141414;
  }
  @media (hover: hover) {
    .sheet:hover {
      transform: translateY(-8px);
    }
  }
  .sheet:focus-visible {
    transform: translateY(-8px);
    outline-offset: -4px;
  }
  .slot {
    align-items: center;
    justify-content: center;
    background: var(--glass);
    color: var(--ink);
    border: 1.5px dashed var(--ink-faint);
    border-bottom: 0;
    text-align: center;
    box-shadow: none;
  }
  .slot span {
    font-weight: 560;
    font-size: var(--t-label);
    line-height: 1.25;
  }
  .slot small {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .kind {
    flex: none;
    font: 360 0.8125rem/1.2 var(--serif);
  }
  b {
    font-weight: 600;
    font-size: var(--t-label);
    line-height: 1.25;
    letter-spacing: -0.01em;
    overflow-wrap: break-word;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    flex: none;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .state {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 9px 3px 7px;
    border-radius: 99px;
    font-size: var(--t-micro);
    font-weight: 600;
    background: rgba(255, 255, 255, 0.72);
    white-space: nowrap;
  }
  .unsure {
    color: #6d4e0c;
  }
  .late {
    color: #8e361d;
  }
  .ok {
    color: #245840;
  }
  .wait {
    color: #34507a;
  }
</style>
