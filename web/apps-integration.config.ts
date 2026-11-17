import {defineConfig} from '@playwright/test';
// Real SDK/CLI/native services/served Vue family integration, separate from UI contracts.
export default defineConfig({testDir:'tests',testMatch:'apps-integration.spec.ts',timeout:180000,expect:{timeout:10000},workers:1,retries:0,reporter:'line',use:{headless:true,actionTimeout:15000,viewport:{width:1280,height:900},trace:'off',video:'off',screenshot:'only-on-failure'}});
