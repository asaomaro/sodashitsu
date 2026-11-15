import { defineConfig } from '@playwright/test';
export default defineConfig({testDir:'tests',testMatch:['browser.spec.ts','extensions-browser.spec.ts','registrations-browser.spec.ts'],timeout:30000,expect:{timeout:8000},workers:1,fullyParallel:false,retries:0,reporter:'line',use:{headless:true,viewport:{width:1280,height:820},trace:'off',video:'off',screenshot:'only-on-failure'}});
