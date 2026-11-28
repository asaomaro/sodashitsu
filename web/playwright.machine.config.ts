import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: 'tests',
  testMatch: ['machine-workspace.spec.ts', 'machine-pane-questions.spec.ts', 'machine-preview-helper.spec.ts', 'machine-clipboard.spec.ts', 'machine-terminal-file-links.spec.ts', 'machine-git.spec.ts', 'machine-terminal-inline-images.spec.ts'],
  timeout: 100_000,
  expect: { timeout: 8000 },
  workers: 1,
  reporter: 'line',
  use: { actionTimeout: 8000, headless: true, viewport: { width: 1280, height: 820 }, trace: 'off', video: 'off', screenshot: 'off' },
});
