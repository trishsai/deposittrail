<script lang="ts">
  // The theme choice as three small pictures of the window: the system's choice shows both.
  import { changeTheme } from '../../lib/design/front';
  import { theme, type Theme } from '../../lib/design/theme.svelte';

  const choices: { id: Theme; label: string; note: string }[] = [
    { id: 'system', label: 'System', note: 'Follows this computer' },
    { id: 'light', label: 'Light', note: 'Tide' },
    { id: 'dark', label: 'Dark', note: 'Cold Front' },
  ];
  let els: HTMLElement[] = $state([]);
  const key = (e: KeyboardEvent) => {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const at = choices.findIndex((c) => c.id === theme.choice);
    const next = (at + step + choices.length) % choices.length;
    changeTheme(choices[next]!.id);
    els[next]?.focus();
  };
</script>

{#snippet picture(mode: 'light' | 'dark')}
  <span class="scene {mode}">
    <i class="rail"></i>
    <i class="wall"></i>
    <i class="line"></i><i class="line two"></i>
    <i class="card" style:left="42%" style:height="24%"></i>
    <i class="card" style:left="61%" style:height="33%"></i>
    <i class="shelf"></i>
  </span>
{/snippet}

<div class="scenes" role="radiogroup" aria-label="Theme" tabindex="-1" onkeydown={key}>
  {#each choices as c, i (c.id)}
    <button
      bind:this={els[i]}
      role="radio"
      aria-checked={theme.choice === c.id}
      tabindex={theme.choice === c.id ? 0 : -1}
      onclick={() => changeTheme(c.id)}
    >
      <span class="frame">
        {@render picture(c.id === 'dark' ? 'dark' : 'light')}
        {#if c.id === 'system'}<span class="half">{@render picture('dark')}</span>{/if}
      </span>
      <b>{c.label}</b>
      <small>{c.note}</small>
    </button>
  {/each}
</div>

<style>
  .scenes {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 172px));
    gap: 14px;
    width: 100%;
    margin-top: 6px;
  }
  button {
    display: grid;
    justify-items: start;
    text-align: left;
    border-radius: 20px;
    transition: transform var(--d-quick) var(--arrive);
  }
  .frame {
    position: relative;
    display: block;
    width: 100%;
    aspect-ratio: 8 / 5;
    margin-bottom: 9px;
    border-radius: 18px;
    box-shadow:
      0 0 0 1px var(--line),
      0 8px 18px -12px rgba(6, 22, 38, 0.6);
    transition: box-shadow var(--d-quick) ease;
  }
  @media (hover: hover) and (pointer: fine) {
    button:hover {
      transform: translateY(-3px);
    }
    button:hover .frame {
      box-shadow:
        0 0 0 1.5px var(--edge-lit),
        var(--sh-lift);
    }
  }
  button:active {
    transform: scale(0.985);
  }
  [aria-checked='true'] .frame {
    box-shadow:
      0 0 0 3px var(--frame-solid),
      0 0 0 5px var(--graphite);
  }
  b {
    font-weight: 600;
    font-size: var(--t-label);
  }
  small {
    color: var(--ink-3);
    font-size: var(--t-micro);
  }
  .scene,
  .half {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    overflow: hidden;
  }
  .half {
    clip-path: polygon(62% 0, 100% 0, 100% 100%, 40% 100%);
  }
  /* The colours of each theme, fixed: a picture of the dark window stays dark by day. */
  .light {
    --p-frame: #edf6f5;
    --p-wall: radial-gradient(70% 90% at 14% 8%, #fff, transparent), linear-gradient(200deg, #aac6cc, #dbe7e7);
    --p-shelf: linear-gradient(100deg, #f3cfb8, #cfe3d4 42%, #b9d3ef);
    --p-card: linear-gradient(160deg, #fbfffe, #a9dccb);
    --p-ink: #123d47;
    --p-rail: #fff;
  }
  .dark {
    --p-frame: #111a2b;
    --p-wall: radial-gradient(80% 60% at 60% 74%, #1f5b80, transparent), #0a0f1a;
    --p-shelf: url('../../lib/design/silk-deep.webp') 40% 0 / 180%;
    --p-card: url('../../lib/design/silk-bright.webp') 30% 40% / 420%;
    --p-ink: #eef6fb;
    --p-rail: #243a5c;
  }
  .scene {
    background: var(--p-frame);
  }
  i {
    position: absolute;
  }
  .rail {
    left: 5%;
    top: 10%;
    bottom: 10%;
    width: 7%;
    border-radius: 9px;
    background: var(--p-rail);
  }
  .wall {
    inset: 8% 5% 8% 16%;
    border-radius: 12px;
    background: var(--p-wall);
  }
  .line {
    left: 23%;
    top: 20%;
    width: 34%;
    height: 7%;
    border-radius: 4px;
    background: var(--p-ink);
  }
  .two {
    top: 32%;
    width: 20%;
    height: 4%;
    opacity: 0.55;
  }
  .card {
    bottom: 40%;
    width: 17%;
    border-radius: 6px 6px 0 0;
    background: var(--p-card);
  }
  .shelf {
    inset: 60% 5% 8% 16%;
    border-radius: 8px 8px 12px 12px;
    background: var(--p-shelf);
  }
</style>
