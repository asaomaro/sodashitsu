import { defineConfig } from '@playwright/test';
import settings from './playwright.config';

export default defineConfig({ ...settings, testMatch: ['pane-display.spec.ts', 'display-browser.spec.ts', 'display-layout-live.spec.ts'] });
