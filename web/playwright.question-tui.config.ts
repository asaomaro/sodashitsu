import { defineConfig } from '@playwright/test';
import settings from './playwright.config';

export default defineConfig({ ...settings, testMatch: ['pane-question-tui.spec.ts'], timeout: 90000 });
