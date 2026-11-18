import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: 'tests',
  testMatch: ['machine-workspace.spec.ts'],
  timeout: 60_000,
  expect: { timeout: 8000 },
  workers: 1,
  reporter: 'line',
  use: { headless: true, viewport: { width: 1280, height: 820 }, trace: 'off', video: 'off', screenshot: 'off' },
});
