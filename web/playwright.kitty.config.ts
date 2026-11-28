import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: 'tests',
  testMatch: ['terminal-kitty-images.spec.ts', 'machine-terminal-kitty-images.spec.ts'],
  timeout: 120_000,
  expect: { timeout: 8000 },
  workers: 1,
  reporter: 'line',
  use: { actionTimeout: 8000, headless: true, viewport: { width: 1280, height: 820 }, trace: 'off', video: 'off', screenshot: 'only-on-failure' },
});
