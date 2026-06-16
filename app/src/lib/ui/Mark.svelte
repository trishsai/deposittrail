<script lang="ts">
  let { size = 24 }: { size?: number } = $props();
</script>

<!-- A D for deposit, split by the trail money takes on its way down to the bank. The curve is the one that shapes the main stage. -->
<svg width={size} height={size} viewBox="0 0 48 48" fill="currentColor" aria-hidden="true">
  <path
    d="M8.500 5.500H23C34.600 5.500 43 13.300 43 24c0 2-.3 3.900-.9 5.700C33.200 30 29.800 26.200 26.600 21.500 23.100 16.300 18.600 12.800 6 12.600V8a2.5 2.5 0 0 1 2.5-2.5Z"
  /><path
    d="M6 18.900c9.200.1 13.100 2.700 16.400 7.500 3.600 5.200 8.100 9.300 16.900 9.600-3.700 4-9.400 6.500-16.300 6.500H8.500A2.5 2.5 0 0 1 6 40Z"
  />
</svg>

<style>
  svg {
    display: block;
  }
</style>
