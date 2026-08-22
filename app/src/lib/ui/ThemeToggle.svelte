<script lang="ts">
  // Sun by day, moon by night. The two trade places in the same spot.
  import { changeTheme } from '../design/front';
  import { theme } from '../design/theme.svelte';
  const label = $derived(theme.dark ? 'Switch to light' : 'Switch to dark');
</script>

<button
  class={['tt key', theme.dark && 'night']}
  aria-label={label}
  onclick={() => changeTheme(theme.dark ? 'light' : 'dark')}
>
  <svg class="sun" viewBox="0 0 24 24" width="17" height="17" aria-hidden="true">
    <circle cx="12" cy="12" r="3.7" /><path
      d="M12 4.200v1.600M12 18.200v1.600M4.200 12h1.600M18.200 12h1.600M6.500 6.500l1.100 1.100M16.400 16.400l1.100 1.100M17.500 6.500l-1.100 1.100M7.600 16.400l-1.100 1.100"
    />
  </svg>
  <svg class="moon" viewBox="0 0 24 24" width="17" height="17" aria-hidden="true">
    <path d="M19 14.200A7.600 7.600 0 0 1 9.800 5a7.600 7.600 0 1 0 9.200 9.200Z" />
  </svg>
  <span class="rail-tip">{label}</span>
</button>

<style>
  .tt {
    position: relative;
    width: var(--orb-s);
    height: var(--orb-s);
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--pearl);
    color: var(--on-pearl);
  }
  svg {
    grid-area: 1 / 1;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.7;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition:
      opacity 200ms ease,
      transform 260ms var(--arrive),
      filter 200ms ease;
  }
  .moon,
  .night .sun {
    opacity: 0;
    transform: rotate(-50deg) scale(0.5);
    filter: blur(2px);
  }
  .night .moon {
    opacity: 1;
    transform: none;
    filter: none;
  }
</style>
