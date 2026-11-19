import { defineConfig } from '@playwright/test';
import settings from './playwright.config';

export default defineConfig({ ...settings, testMatch: ['terminal-clipboard.spec.ts'] });
