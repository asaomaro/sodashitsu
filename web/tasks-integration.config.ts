import {defineConfig} from '@playwright/test';
export default defineConfig({testDir:'tests',testMatch:'tasks-integration.spec.ts',timeout:120000,expect:{timeout:10000},workers:1,retries:0,reporter:'line',use:{headless:true,actionTimeout:15000,viewport:{width:1600,height:1000},trace:'off',video:'off',screenshot:'only-on-failure'}});
