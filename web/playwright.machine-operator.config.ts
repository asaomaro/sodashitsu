import { defineConfig } from '@playwright/test';
import machine from './playwright.machine.config';

export default defineConfig({
  ...machine,
  testMatch: ['machine-operator-web.spec.ts', 'machine-workspace.spec.ts'],
});
