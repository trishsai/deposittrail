<script lang="ts" module>
  // 24 px grid, one 1.7 px weight. Drawn for DepositTrail.
  export const icons: Record<string, string> = {
    home: '<rect x="4" y="4" width="7" height="7" rx="2" fill="currentColor" stroke="none"/><rect x="13" y="4" width="7" height="7" rx="2" fill="currentColor" stroke="none"/><rect x="4" y="13" width="7" height="7" rx="2" fill="currentColor" stroke="none"/><rect x="13" y="13" width="7" height="7" rx="2" fill="currentColor" stroke="none"/>',
    moneyin:
      '<path d="M12 4v10.5M7.5 10.2 12 14.7l4.5-4.5"/><path d="M4.5 15.5v1.7A2.8 2.8 0 0 0 7.3 20h9.4a2.8 2.8 0 0 0 2.8-2.8v-1.7"/>',
    moneyout:
      '<path d="M12 14.7V4.2M7.5 8.7 12 4.2l4.5 4.5"/><path d="M4.5 15.5v1.7A2.8 2.8 0 0 0 7.3 20h9.4a2.8 2.8 0 0 0 2.8-2.8v-1.7"/>',
    calendar:
      '<rect x="4" y="5.2" width="16" height="15" rx="3.6"/><path d="M4.3 10h15.4M8.4 3.4v3.2M15.6 3.4v3.2"/><circle cx="15.2" cy="14.8" r="1.5" fill="currentColor" stroke="none"/>',
    fees: '<path d="M7 17 17 7"/><circle cx="7.8" cy="7.8" r="2.6"/><circle cx="16.2" cy="16.2" r="2.6"/>',
    invoice:
      '<path d="M7.6 3.8h6.1L18.6 8.7v8.7a2.8 2.8 0 0 1-2.8 2.8H8.2a2.8 2.8 0 0 1-2.8-2.8V6.6a2.8 2.8 0 0 1 2.2-2.8Z"/><path d="M13.6 4v3a2 2 0 0 0 2 2h2.8M8.8 12.8h6.2M8.8 16.2h3.8"/>',
    repeat:
      '<path d="M5 11.2a7 7 0 0 1 12.6-3.4l1.2 1.5M19 12.8a7 7 0 0 1-12.6 3.4l-1.2-1.5"/><path d="M19.2 5.4v4h-4M4.8 18.6v-4h4"/>',
    dispute:
      '<path d="M12 3.8 5.2 6.3v5.2c0 4.2 2.8 7.4 6.8 8.7 4-1.300 6.800-4.500 6.800-8.700V6.300Z"/><path d="M12 8.700v3.800"/><circle cx="12" cy="15.500" r=".6" fill="currentColor"/>',
    records: '<path d="M4 8.300 12 4.200l8 4.100-8 4.100Z"/><path d="m4 12.200 8 4.100 8-4.100M4 16l8 4.100 8-4.100"/>',
    gear: '<circle cx="12" cy="12" r="2.700"/><path d="M12 3.700l1.700 2.200 2.700-.6.6 2.700 2.5 1.200-1.200 2.800 1.200 2.5-2.5 1.300-.6 2.700-2.700-.600L12 20.300l-1.700-2.400-2.700.6-.6-2.700-2.5-1.300 1.200-2.5-1.200-2.800L7 8l.6-2.700 2.700.6Z"/>',
    search: '<circle cx="11" cy="11" r="5.800"/><path d="m15.500 15.500 3.700 3.700"/>',
    open: '<path d="M7.500 16.500 16.500 7.500M9.200 7.500h7.300v7.300"/>',
    plus: '<path d="M12 5.500v13M5.500 12h13"/>',
    check: '<path d="m6 12.600 4 4L18.200 8"/>',
    copy: '<rect x="8.500" y="8.500" width="11" height="11" rx="2.600"/><path d="M5.800 15.300A2.300 2.300 0 0 1 4.500 13.200V7.100a2.600 2.600 0 0 1 2.600-2.600h6.100a2.300 2.300 0 0 1 2.100 1.300"/>',
    clock: '<circle cx="12" cy="12" r="7.600"/><path d="M12 7.800V12l2.800 1.800"/>',
    gap: '<path d="M4 12h5M15 12h5"/><path d="m10.700 15 2.600-6"/>',
    x: '<path d="m7 7 10 10M17 7 7 17"/>',
    back: '<path d="M14.500 6.500 9 12l5.500 5.500"/>',
    sale: '<path d="M6 8h12l1 10.400a1.600 1.600 0 0 1-1.600 1.700H6.600A1.600 1.600 0 0 1 5 18.400Z"/><path d="M9 10.500V7a3 3 0 0 1 6 0v3.500"/>',
    processor: '<rect x="3.800" y="5.800" width="16.400" height="12.400" rx="3"/><path d="M4 10h16M7.400 14.600h3"/>',
    payout: '<path d="M4.500 12h13M12.5 7l5 5-5 5"/>',
    bank: '<path d="M4.500 9.500 12 5l7.500 4.500ZM6.500 12v4.500M10.200 12v4.500M13.800 12v4.500M17.500 12v4.500M4.500 19h15"/>',
    flour:
      '<path d="M7 8.500h10l1.200 9.600a2 2 0 0 1-2 2.100H7.800a2 2 0 0 1-2-2.100Z"/><path d="M8 8.500 7 4.700h10l-1 3.800M12 12v4.600M9.800 13.500 12 14.800l2.200-1.300"/>',
    spark:
      '<path d="M12 4.500c.6 4.300 2.900 6.700 7.500 7.500-4.600.8-6.900 3.200-7.500 7.500-.6-4.300-2.900-6.700-7.500-7.500 4.600-.8 6.900-3.200 7.500-7.500Z"/>',
    sliders: '<path d="M5 8h8M17 8h2M5 16h2M11 16h8"/><circle cx="15" cy="8" r="2"/><circle cx="9" cy="16" r="2"/>',
  };
</script>

<script lang="ts">
  let { name, size = 22, w = 1.7 }: { name: string; size?: number; w?: number } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width={w}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {@html icons[name] ?? ''}
</svg>

<style>
  svg {
    display: block;
    flex: none;
  }
</style>
