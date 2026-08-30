import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, host: '127.0.0.1' },
  // One stylesheet, read at start: split styles let a section paint a frame before its own arrive,
  // and made the order of the rules depend on which section was opened first.
  build: { target: ['es2022', 'safari16', 'chrome110'], cssCodeSplit: false },
});
