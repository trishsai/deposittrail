<script lang="ts">
  import { tween } from '../design/motion';
  let { ppm, label }: { ppm: number; label: string } = $props();
  let v = $state(0);
  const t = tween((x) => (v = x));
  $effect(() => {
    t.to(ppm / 1e6, 1150);
  });
  const R = 112,
    r2 = 99,
    cx = 122,
    cy = 122,
    ticks = 74;
  const pt = (a: number, r: number): [number, number] => [cx - Math.cos(a) * r, cy - Math.sin(a) * r];
  const marks = Array.from({ length: ticks }, (_, i) => {
    const a = (Math.PI * (i + 0.5)) / ticks;
    return [...pt(a, r2), ...pt(a, r2 - 8)] as [number, number, number, number];
  });
  const arc = (a: number, b: number, r: number) => {
    const [x, y] = pt(a, r),
      [X, Y] = pt(b, r);
    return `M${x} ${y}A${r} ${r} 0 0 1 ${X} ${Y}`;
  };
</script>

<div class="g" role="img" aria-label={label}>
  <svg viewBox="0 0 244 132" aria-hidden="true">
    {#if v < 0.985}<path
        d={arc(Math.PI * Math.min(1, v + 0.028), Math.PI, R)}
        stroke="var(--bar-2)"
        stroke-width="5.5"
        stroke-linecap="round"
        fill="none"
      />{/if}
    {#if v > 0.004}<path
        d={arc(0, Math.PI * v, R)}
        stroke="var(--graphite)"
        stroke-width="5.5"
        stroke-linecap="round"
        fill="none"
      />{/if}
    {#each { length: ticks } as _, i}
      <line
        x1={marks[i]![0]}
        y1={marks[i]![1]}
        x2={marks[i]![2]}
        y2={marks[i]![3]}
        stroke="var(--ink)"
        stroke-width="1.15"
        opacity={(i + 0.5) / ticks <= v ? 0.5 : 0.2}
      />{/each}
  </svg>
  <div class="v num">{Math.floor(v * 100 + 1e-6)}<span>%</span></div>
</div>

<style>
  .g {
    position: relative;
    width: 100%;
    container-type: inline-size;
  }
  svg {
    display: block;
    width: 100%;
    overflow: visible;
  }
  .v {
    position: absolute;
    inset: auto 0 0;
    text-align: center;
    font-size: clamp(2.25rem, 24cqi, 7rem);
    font-weight: 600;
    letter-spacing: -0.045em;
    line-height: 1;
  }
  .v span {
    font-size: 0.72em;
    letter-spacing: -0.02em;
    margin-left: 0.02em;
  }
</style>
