<script lang="ts">
  // Weeks stand side by side. Height is what is due; the line is the cash left after each week.
  interface Week {
    id: string;
    label: string;
    out: number;
    in: number;
    balance: number;
    low: number;
    outText: string;
    inText: string;
    note?: string;
    tight?: boolean;
    /** Spoken balance, so the line is not only visual. */
    balanceText?: string;
  }
  let {
    weeks,
    sel = $bindable(0),
    width,
    height,
    onopen,
  }: {
    weeks: Week[];
    sel?: number;
    width: number;
    height: number;
    onopen?: (w: Week, el: HTMLElement) => void;
  } = $props();
  const pad = 26,
    gap = 9;
  const cw = $derived((width - pad * 2 - gap * (weeks.length - 1)) / weeks.length),
    room = $derived(height - 266);
  const mo = $derived(Math.max(...weeks.map((w) => w.out))),
    mb = $derived(Math.max(...weeks.map((w) => w.balance), 1) * 1.08),
    // The line may go below zero; the scale then starts there and zero is drawn.
    floor = $derived(Math.min(0, ...weeks.map((w) => Math.min(w.balance, w.low))) * 1.15);
  const px = (i: number) => pad + i * (cw + gap) + cw / 2;
  const py = (v: number) => height - 112 - ((v - floor) / (mb - floor)) * Math.max(24, height - 378);
  const tall = (w: Week) => 104 + (room - 104) * (w.out / (mo || 1));
  const curve = (k: 'balance' | 'low') =>
    weeks
      .map((w, i) => {
        const x = px(i),
          y = py(w[k]);
        if (!i) return `M${x} ${y}`;
        const X = px(i - 1),
          Y = py(weeks[i - 1]![k]),
          m = (x - X) * 0.42;
        return `C${X + m} ${Y} ${x - m} ${y} ${x} ${y}`;
      })
      .join('');
  const band = $derived(
    curve('balance') +
      weeks
        .map((_, j) => {
          const i = weeks.length - 1 - j;
          const x = px(i),
            y = py(weeks[i]!.low);
          if (!j) return `L${x} ${y}`;
          const X = px(i + 1),
            Y = py(weeks[i + 1]!.low),
            m = (X - x) * 0.42;
          return `C${X - m} ${Y} ${x + m} ${y} ${x} ${y}`;
        })
        .join('') +
      'Z',
  );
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
    sel = Math.max(0, Math.min(weeks.length - 1, sel + d));
    els[sel]?.focus();
  };
</script>

<div class="wk" role="toolbar" tabindex="-1" aria-label="Weeks ahead" onkeydown={key}>
  {#each weeks as w, i (w.id)}<button
      bind:this={els[i]}
      class={['w stand', w.tight && 'tight', i === sel && 'on']}
      aria-pressed={i === sel}
      tabindex={i === sel ? 0 : -1}
      aria-label="Week of {w.label}: {w.outText} due, {w.inText} expected{w.balanceText
        ? `, ${w.balanceText} left at the end`
        : ''}. {w.note ?? ''}"
      style:left="{pad + i * (cw + gap)}px"
      style:width="{cw}px"
      style:height="{room + 30}px"
      style:--y="{entered ? room - tall(w) : room + 30}px"
      style:transition-delay="{entered ? 0 : i * 45}ms"
      onclick={() => (i === sel ? onopen?.(w, els[i]!) : (sel = i))}
    >
      <span class={['mat', w.tight ? 'm-champagne' : 'plain']}></span>
    </button>
    <div
      class={['tx', w.tight && 'dark']}
      aria-hidden="true"
      style:left="{pad + i * (cw + gap)}px"
      style:width="{cw}px"
    >
      <span class="l">{w.label}</span><b class="num">{w.outText}</b><small>{w.note ?? 'due'}</small>
    </div>{/each}
  <svg {width} {height} aria-hidden="true">
    <defs>
      <clipPath id="tight">
        {#each weeks as w, i (w.id)}{#if w.tight}<rect
              x={pad + i * (cw + gap)}
              y={height - tall(w)}
              width={cw}
              height={tall(w)}
            />{/if}{/each}
      </clipPath>
    </defs>
    {#if floor < 0}<line
        x1={pad}
        x2={width - pad}
        y1={py(0)}
        y2={py(0)}
        stroke="var(--st-late)"
        stroke-width="1.2"
        stroke-dasharray="2 5"
      /><text x={width - pad} y={py(0) - 5} text-anchor="end" class="zero">$0</text>{/if}
    <path d={band} fill="var(--bar-on)" opacity=".13" /><path
      d={curve('balance')}
      fill="none"
      stroke="var(--graphite)"
      stroke-width="2.5"
      stroke-linecap="round"
    />{#each weeks as w, i}<circle
        cx={px(i)}
        cy={py(w.balance)}
        r={i === sel ? 6 : 4}
        fill={i === sel ? 'var(--graphite)' : 'var(--shelf)'}
        stroke="var(--graphite)"
        stroke-width="2"
      />{/each}
    <!-- The part that crosses a pale card is drawn again in the card's own ink. -->
    <g clip-path="url(#tight)">
      <path d={curve('balance')} fill="none" stroke="var(--on-mat)" stroke-width="2.5" />
      {#each weeks as w, i}{#if w.tight}<circle
            cx={px(i)}
            cy={py(w.balance)}
            r={i === sel ? 6 : 4}
            fill="var(--on-mat)"
          />{/if}{/each}
    </g>
  </svg>
</div>

<style>
  .wk {
    position: absolute;
    inset: 0;
    /* clip, not hidden: focusing a card must not scroll the row up into the headline */
    overflow: clip;
  }
  .w {
    position: absolute;
    bottom: -30px;
    border-radius: 26px 26px 0 0;
    padding: 14px 14px;
    color: var(--ink);
    transform: translate3d(0, var(--y), 0);
    transition: transform var(--d-open) var(--drawer);
    isolation: isolate;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: flex-start;
  }
  .mat {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    z-index: -1;
    box-shadow:
      inset 0 1px 0 var(--tile-edge),
      inset 0 0 0 1px color-mix(in srgb, var(--tile-edge) 45%, transparent);
  }
  .plain {
    background: var(--glass);
  }
  .tight {
    color: var(--on-mat);
  }
  .tight .mat {
    box-shadow:
      var(--sh-card),
      inset 0 1px 0 #fff;
  }
  .tx {
    position: absolute;
    bottom: 0;
    height: 94px;
    padding: 0 14px;
    pointer-events: none;
    z-index: 4;
    color: var(--ink);
  }
  .dark {
    color: var(--on-mat);
  }
  .dark small {
    opacity: 0.9;
  }
  .l {
    display: block;
    font: 360 var(--t-lead)/1.2 var(--serif);
    white-space: nowrap;
  }
  b {
    display: block;
    margin-top: 3px;
    font-size: var(--t-title);
    font-weight: 600;
    letter-spacing: -0.026em;
    line-height: 1.2;
  }
  small {
    font-size: var(--t-micro);
    opacity: 0.75;
    line-height: 1.25;
    display: block;
  }
  svg {
    position: absolute;
    inset: 0;
    pointer-events: none;
    z-index: 3;
  }
  .on {
    z-index: 2;
  }
  /* The tight week stands forward with a notch cut in its top edge. */
  .tight .mat {
    -webkit-mask: radial-gradient(circle 15px at 50% 0, transparent 98%, #000);
    mask: radial-gradient(circle 15px at 50% 0, transparent 98%, #000);
  }
  .zero {
    font-size: var(--t-micro);
    fill: var(--st-late);
  }
  .on .plain {
    background: linear-gradient(160deg, var(--pearl), color-mix(in srgb, var(--pearl) 55%, transparent));
  }
  @media (hover: hover) {
    .w:not(.on):hover {
      transform: translate3d(0, calc(var(--y) - 6px), 0);
    }
  }
</style>
