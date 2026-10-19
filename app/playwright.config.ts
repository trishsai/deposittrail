import { defineConfig, devices } from '@playwright/test';

// The built interface against dt-bridge on a temporary database. Nothing here touches real records.
export const UI_PORT = Number(process.env.DT_UI_PORT ?? 1445);
export const BRIDGE_PORT = Number(process.env.DT_BRIDGE_PORT ?? 7885);
const viewport = { width: 1440, height: 900 };

export default defineConfig({
  testDir: 'tests',
  // One bridge port, so one test at a time. "Parallel" here only lets the check workflow divide the
  // tests between machines evenly.
  workers: 1,
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  timeout: 120_000,
  expect: { timeout: 20_000 },
  reporter: process.env.CI ? [['list'], ['github']] : 'list',
  globalSetup: './tests/support/setup.ts',
  use: { baseURL: `http://127.0.0.1:${UI_PORT}`, actionTimeout: 20_000, trace: 'retain-on-failure' },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'], viewport } },
    { name: 'webkit', use: { ...devices['Desktop Safari'], viewport } },
  ],
  webServer: {
    command: `npx vite build --outDir dist-test && npx vite preview --outDir dist-test --host 127.0.0.1 --port ${UI_PORT} --strictPort`,
    url: `http://127.0.0.1:${UI_PORT}`,
    env: { VITE_BRIDGE: `http://127.0.0.1:${BRIDGE_PORT}` },
    reuseExistingServer: false,
    timeout: 300_000,
  },
});
