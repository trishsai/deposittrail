import { fileURLToPath } from 'node:url';
import { defineConfig } from 'vite';

const here = (p: string) => fileURLToPath(new URL(p, import.meta.url));
const pages = ['index', 'docs/getting-started', 'docs/import-formats', 'docs/privacy', 'docs/how-matching-works'];

export default defineConfig({
  root: 'pages',
  publicDir: '../public',
  base: './',
  server: { host: '127.0.0.1', port: 1437, fs: { allow: [here('..')] } },
  preview: { host: '127.0.0.1', port: 1437 },
  build: {
    outDir: '../dist',
    emptyOutDir: true,
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
    target: ['es2022', 'safari16', 'chrome110'],
    rollupOptions: { input: Object.fromEntries(pages.map((p) => [p, here(`pages/${p}.html`)])) },
  },
});
