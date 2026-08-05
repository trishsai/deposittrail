<script lang="ts">
  // The evidence packet as overlapping sheets: present ones are paper, missing ones dashed outlines.
  import type { EvidenceSlot } from '../../lib/api/types';
  import Icon from '../../lib/ui/Icon.svelte';
  import { plural } from '../../lib/format';
  import { shortKind } from './words';

  let {
    slots,
    focus = $bindable(0),
    width,
    height,
    onopen,
  }: {
    slots: EvidenceSlot[];
    focus?: number;
    width: number;
    height: number;
    onopen: (s: EvidenceSlot, el: HTMLElement) => void;
  } = $props();
  const LAP = 0.62;
  const cw = $derived(
    Math.max(122, Math.min(Math.max(196, width * 0.18), (width - 56) / (1 + (slots.length - 1) * LAP))),
  );
  const step = $derived(slots.length > 1 ? Math.min(cw * LAP, (width - 56 - cw) / (slots.length - 1)) : 0);
  // Display text grows with the stage, so the packet leaves it more room on wide windows.
  const above = $derived(272 + Math.max(0, Math.min(30, (width - 900) * 0.07)));
  const vis = $derived(Math.max(110, Math.min(cw * 1.16, height - above)));
  const mats = ['m-champagne', 'm-pearl', 'm-iris', 'm-tide'];
  let els: HTMLElement[] = $state([]),
    entered = $state(false);
  $effect(() => {
    const t = setTimeout(() => (entered = true), 60);
    return () => clearTimeout(t);
  });
  const key = (e: KeyboardEvent) => {
    const d = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    focus = Math.max(0, Math.min(slots.length - 1, focus + d));
    els[focus]?.focus();
  };
</script>

<div class="packet" role="toolbar" tabindex="-1" aria-label="Evidence packet" onkeydown={key}>
  {#each slots as s, i (s.kind)}
    {const d = $derived(Math.abs(i - focus))}
    <button
      bind:this={els[i]}
      class={['sheet', i === focus && 'front', !s.present && 'void', i > focus && 'right']}
      tabindex={i === focus ? 0 : -1}
      aria-pressed={i === focus}
      aria-label="{s.label}: {s.present ? plural(s.items.length, 'document') : 'missing'}"
      title="{s.label}: {s.present ? plural(s.items.length, 'document') : 'missing'}"
      style:width="{cw}px"
      style:height="{vis + 46}px"
      style:margin-left="{-cw / 2}px"
      style:z-index={20 - d}
      style:--x="{(i - (slots.length - 1) / 2) * step}px"
      style:--y="{entered ? (d === 0 ? 0 : 14 + Math.min(d, 4) * 9) : vis + 46}px"
      style:--strip="{step - 14}px"
      onclick={() => (i === focus ? onopen(s, els[i]!) : (focus = i))}
    >
      <span class={['mat', s.present && mats[i % mats.length]]}></span>
      <span class="hd">{i === focus ? s.label : shortKind[s.kind]}</span>
      <span class="state">
        {#if i === focus}<Icon name={s.present ? 'check' : 'gap'} size={14} w={2.2} />{/if}
        {s.present
          ? i === focus
            ? plural(s.items.length, 'document')
            : ''
          : s.required
            ? 'Missing'
            : i === focus
              ? 'Not attached'
              : 'None'}
      </span>
      {#if s.present}<span class="rules" aria-hidden="true"></span>{/if}
    </button>
  {/each}
</div>

<style>
  .packet {
    position: absolute;
    inset: 0;
    overflow: clip;
    pointer-events: none;
  }
  .sheet {
    position: absolute;
    left: 50%;
    bottom: -46px;
    pointer-events: auto;
    border-radius: 22px;
    box-shadow: var(--sh-card);
    color: #1a1a1b;
    transform: translate3d(var(--x), var(--y), 0);
    transition: transform var(--d-open) var(--drawer);
    isolation: isolate;
  }
  .mat {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    z-index: -1;
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.5);
  }
  .hd,
  .state {
    position: absolute;
    left: 14px;
    width: var(--strip);
  }
  .hd {
    top: 13px;
    font: 360 0.875rem/1.2 var(--serif);
  }
  .state {
    top: 34px;
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: var(--t-micro);
    font-weight: 600;
  }
  .front .hd,
  .front .state {
    width: auto;
    right: 14px;
  }
  .front .hd {
    font-size: 1.0625rem;
  }
  .front .state {
    top: auto;
    bottom: auto;
    top: 62px;
    font-size: var(--t-label);
  }
  .right .hd,
  .right .state {
    left: auto;
    right: 6px;
  }
  .rules {
    position: absolute;
    left: 14px;
    right: 14px;
    top: 94px;
    bottom: 56px;
    display: none;
    background: repeating-linear-gradient(180deg, rgba(30, 30, 40, 0.13) 0 2px, transparent 2px 11px);
    -webkit-mask: linear-gradient(90deg, #000 62%, transparent);
    mask: linear-gradient(90deg, #000 62%, transparent);
  }
  .front .rules {
    display: block;
  }
  .void {
    color: var(--ink);
    box-shadow: none;
  }
  .void .mat {
    background: var(--satin-base);
    box-shadow: none;
    outline: 1.5px dashed var(--ink-3);
    outline-offset: -2px;
  }
  :global([data-theme='dark']) .sheet:not(.void) {
    filter: brightness(0.86);
  }
  @media (hover: hover) {
    .sheet:not(.front):hover {
      transform: translate3d(var(--x), calc(var(--y) - 8px), 0);
    }
  }
</style>
