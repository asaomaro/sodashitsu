import { defineConfig } from '@playwright/test';
export default defineConfig({testDir:'tests',outputDir:'test-results-file-links-local',testMatch:'terminal-file-links.spec.ts',timeout:120_000,expect:{timeout:12_000},workers:1,retries:0,reporter:'line',use:{actionTimeout:8000,headless:true,viewport:{width:1280,height:820},trace:'off',video:'off',screenshot:'only-on-failure'}});
